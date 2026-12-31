package io.github.porchside.terminal

import android.annotation.SuppressLint
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Rect
import android.graphics.Typeface
import android.view.ActionMode
import android.view.GestureDetector
import android.view.HapticFeedbackConstants
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import androidx.compose.ui.graphics.toArgb
import androidx.core.content.getSystemService
import io.github.porchside.base.Typing
import io.github.porchside.base.isFromRemote
import io.github.porchside.base.needsNoHelp
import io.github.porchside.base.showKeyboard
import io.github.porchside.core.Cursor
import io.github.porchside.core.Held
import io.github.porchside.core.TerminalKey
import io.github.porchside.look.isTv
import io.github.porchside.look.night
import kotlin.math.ceil

/** Draws the letters, and listens to keyboards and fingers. */
@SuppressLint("ViewConstructor")
class TerminalView(context: Context, private val line: TerminalLine) : View(context) {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.SUBPIXEL_TEXT_FLAG).apply {
        val size = if (isTv) 14f else if (resources.configuration.smallestScreenWidthDp >= 600) 15f else 13f
        textSize = android.util.TypedValue.applyDimension(android.util.TypedValue.COMPLEX_UNIT_SP, size, resources.displayMetrics)
        typeface = Typeface.MONOSPACE
    }
    private val fill = Paint()
    private val fonts = listOf(Typeface.NORMAL, Typeface.BOLD, Typeface.ITALIC, Typeface.BOLD_ITALIC).map { Typeface.create(Typeface.MONOSPACE, it) }
    private val wide = paint.measureText("W")
    private val high = ceil((paint.descent() - paint.ascent()) * 1.12f)
    private val rise = (high - (paint.descent() - paint.ascent())) / 2 - paint.ascent()

    private var wasOpen = false
    private var chosen: Pair<Cursor, Cursor>? = null
    private var isChoosing = false
    private var dragged = 0f
    private var accent = 0
    private var menu: ActionMode? = null
    private val clipboard get() = context.getSystemService<ClipboardManager>()

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        contentDescription = "Terminal"
        defaultFocusHighlightEnabled = false
    }

    fun refresh(isOpen: Boolean) {
        invalidate()
        if (isOpen && !wasOpen && !isTv) showKeyboard()
        wasOpen = isOpen
    }

    /** What someone who can't see it hears, and what tests read. */
    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        info.viewIdResourceName = "terminal"
        info.text = line.core.sheet().rows.joinToString("\n") { row -> row.runs.joinToString("") { it.text } }.trim()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        // Not while Compose is still laying out what shows this.
        post { line.fit((w / wide).toInt(), (h / high).toInt()) }
    }

    override fun onDraw(canvas: Canvas) {
        val sheet = line.core.sheet()
        val box = { column: Int, row: Int, columns: Int, colour: Int ->
            fill.color = colour
            canvas.drawRect(column * wide, row * high, (column + columns) * wide, (row + 1) * high, fill)
        }
        sheet.rows.forEachIndexed { number, row ->
            for (run in row.runs) {
                run.paper?.let { box(run.column.toInt(), number, run.columns.toInt(), solid(it)) }
                paint.typeface = fonts[(if (run.bold) 1 else 0) + (if (run.italic) 2 else 0)]
                paint.isUnderlineText = run.underline
                paint.color = solid(run.ink)
                canvas.drawText(run.text, run.column.toInt() * wide, number * high + rise, paint)
            }
        }
        chosen?.let { (one, other) ->
            val (first, last) = sort(one, other)
            for (row in first.row.toInt()..last.row.toInt()) {
                val from = if (row == first.row.toInt()) first.column.toInt() else 0
                val to = if (row == last.row.toInt()) last.column.toInt() + 1 else (width / wide).toInt()
                if (to > from) box(from, row, to - from, night.leaf.copy(alpha = 0.4f).toArgb())
            }
        }
        sheet.cursor?.let { box(it.column.toInt(), it.row.toInt(), 1, night.lamp.copy(alpha = if (isFocused) 0.65f else 0.3f).toArgb()) }
    }

    private fun solid(number: UInt) = 0xFF000000.toInt() or number.toInt()

    // Keyboards

    override fun onCheckIsTextEditor() = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection = Typing(
        this, outAttrs,
        { text ->
            for ((number, part) in text.split('\n').withIndex()) {
                if (number > 0) line.press(TerminalKey.ENTER)
                if (part.isNotEmpty()) line.type(part)
            }
        },
        { line.press(TerminalKey.BACKSPACE) },
    )

    override fun onKeyPreIme(keyCode: Int, event: KeyEvent) =
        event.action == KeyEvent.ACTION_DOWN && !event.isFromRemote && !event.isSystem && needsNoHelp && onKeyDown(keyCode, event)

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (event.isFromRemote && keyCode in KeyEvent.KEYCODE_DPAD_UP..KeyEvent.KEYCODE_DPAD_CENTER) return super.onKeyDown(keyCode, event)
        // This one belongs to the system.
        if (event.isMetaPressed) return super.onKeyDown(keyCode, event)
        val held = Held(event.isShiftPressed, event.isAltPressed, event.isCtrlPressed)
        // Keys on the screen count as held as well.
        val both = Held(held.shift, held.alt || line.held.alt, held.control || line.held.control)
        KEYS[keyCode]?.let {
            line.press(it, both)
            return true
        }
        if (held.control && held.shift && keyCode == KeyEvent.KEYCODE_V) {
            paste()
            return true
        }
        val typed = event.unicodeChar
        val plain = event.getUnicodeChar(event.metaState and KeyEvent.META_SHIFT_MASK)
        when {
            // The right Alt key types letters such as @ on many keyboards.
            typed and KeyCharacterMap.COMBINING_ACCENT != 0 -> accent = typed and KeyCharacterMap.COMBINING_ACCENT_MASK
            (both.control || both.alt) && plain != 0 && (typed == 0 || typed == plain || both.control) -> line.type(String(Character.toChars(plain)), both)
            typed != 0 -> {
                val letter = if (accent != 0) KeyCharacterMap.getDeadChar(accent, typed).takeIf { it != 0 } ?: typed else typed
                accent = 0
                line.type(String(Character.toChars(letter)), Held(shift = false, alt = false, control = false))
            }
            else -> return super.onKeyDown(keyCode, event)
        }
        return true
    }

    // Fingers

    private val gestures = GestureDetector(context, object : GestureDetector.SimpleOnGestureListener() {
        override fun onDown(e: MotionEvent): Boolean {
            dragged = 0f
            return true
        }

        override fun onSingleTapUp(e: MotionEvent): Boolean {
            if (chosen == null) showKeyboard() else forget()
            return true
        }

        override fun onScroll(e1: MotionEvent?, e2: MotionEvent, distanceX: Float, distanceY: Float): Boolean {
            // Pulling down shows what was before.
            dragged -= distanceY
            val rows = (dragged / high).toInt()
            if (rows != 0) {
                dragged -= rows * high
                forget()
                scroll(rows, e2)
            }
            return true
        }

        override fun onLongPress(e: MotionEvent) {
            val place = cursor(e)
            val word = line.core.wordAt(place)
            chosen = if (word.size == 2) word[0] to word[1] else place to place
            isChoosing = true
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            invalidate()
        }
    })

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        gestures.onTouchEvent(event)
        if (isChoosing) {
            when (event.actionMasked) {
                MotionEvent.ACTION_MOVE -> {
                    chosen = chosen?.copy(second = cursor(event))
                    invalidate()
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_CANCEL -> {
                    isChoosing = false
                    menu = startActionMode(choices, ActionMode.TYPE_FLOATING)
                }
            }
        }
        return true
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_SCROLL) return super.onGenericMotionEvent(event)
        scroll((event.getAxisValue(MotionEvent.AXIS_VSCROLL) * 3).toInt(), event)
        return true
    }

    private fun scroll(rows: Int, event: MotionEvent) {
        val place = cursor(event)
        if (rows != 0) line.scroll(rows, place.column, place.row)
    }

    private fun cursor(event: MotionEvent) = Cursor(
        (event.y.coerceIn(0f, height - 1f) / high).toInt().toUShort(), (event.x.coerceIn(0f, width - 1f) / wide).toInt().toUShort(),
    )

    private fun sort(one: Cursor, other: Cursor) =
        if (compareValuesBy(one, other, { it.row }, { it.column }) <= 0) one to other else other to one

    private fun forget() {
        if (chosen == null) return
        chosen = null
        menu?.finish()
        invalidate()
    }

    // Copying

    private val choices = object : ActionMode.Callback2() {
        override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
            menu.add(0, android.R.id.copy, 0, android.R.string.copy)
            if (clipboard?.hasPrimaryClip() == true) menu.add(0, android.R.id.paste, 1, android.R.string.paste)
            return true
        }

        override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false

        override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
            if (item.itemId == android.R.id.copy) copy() else paste()
            forget()
            return true
        }

        override fun onDestroyActionMode(mode: ActionMode) {
            menu = null
            forget()
        }

        override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
            val (from, to) = chosen?.let { (one, other) -> sort(one, other) } ?: return
            outRect.set(0, (from.row.toInt() * high).toInt(), width, ((to.row.toInt() + 1) * high).toInt())
        }
    }

    private fun copy() {
        val (from, to) = chosen?.let { (one, other) -> sort(one, other) } ?: return
        clipboard?.setPrimaryClip(ClipData.newPlainText("Terminal", line.core.textBetween(from, to)))
    }

    fun paste() {
        clipboard?.primaryClip?.getItemAt(0)?.coerceToText(context)?.let { line.paste(it.toString()) }
    }

    private companion object {
        val KEYS = mapOf(
            KeyEvent.KEYCODE_ENTER to TerminalKey.ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER to TerminalKey.ENTER,
            KeyEvent.KEYCODE_TAB to TerminalKey.TAB, KeyEvent.KEYCODE_ESCAPE to TerminalKey.ESCAPE,
            KeyEvent.KEYCODE_DEL to TerminalKey.BACKSPACE, KeyEvent.KEYCODE_FORWARD_DEL to TerminalKey.DELETE,
            KeyEvent.KEYCODE_INSERT to TerminalKey.INSERT, KeyEvent.KEYCODE_DPAD_UP to TerminalKey.UP,
            KeyEvent.KEYCODE_DPAD_DOWN to TerminalKey.DOWN, KeyEvent.KEYCODE_DPAD_LEFT to TerminalKey.LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT to TerminalKey.RIGHT, KeyEvent.KEYCODE_MOVE_HOME to TerminalKey.HOME,
            KeyEvent.KEYCODE_MOVE_END to TerminalKey.END, KeyEvent.KEYCODE_PAGE_UP to TerminalKey.PAGE_UP,
            KeyEvent.KEYCODE_PAGE_DOWN to TerminalKey.PAGE_DOWN,
        ) + (0..11).associate { KeyEvent.KEYCODE_F1 + it to TerminalKey.valueOf("F${it + 1}") }
    }
}
