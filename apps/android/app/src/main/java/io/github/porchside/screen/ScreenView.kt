package io.github.porchside.screen

import android.annotation.SuppressLint
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.view.HapticFeedbackConstants
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.accessibility.AccessibilityNodeInfo
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import io.github.porchside.base.Typing
import io.github.porchside.base.isFromRemote
import io.github.porchside.core.Key
import io.github.porchside.core.translateKey
import io.github.porchside.look.isTv

/** Shows the screen, and listens to fingers, mice, keyboards and remotes. */
@SuppressLint("ViewConstructor")
class ScreenView(context: Context, private val line: ScreenLine, private val onTools: () -> Unit) : View(context) {
    private val density = resources.displayMetrics.density
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val edge = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        style = Paint.Style.STROKE
        strokeJoin = Paint.Join.ROUND
        strokeWidth = 1.7f
        color = Color.WHITE
    }
    private val inside = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.BLACK }
    private val arrow = Path().apply {
        moveTo(0f, 0f)
        lineTo(7.5f, 19f)
        lineTo(10.1f, 11.1f)
        lineTo(18f, 8.5f)
        close()
    }
    private val whole = RectF()
    private var pointer: Bitmap? = null
    private var pointerX = 0
    private var pointerY = 0
    private val hold = Runnable { if (line.fingers.hold()) performHapticFeedback(HapticFeedbackConstants.LONG_PRESS) }

    init {
        defaultFocusHighlightEnabled = false
        contentDescription = "The screen of ${line.device.name}"
    }

    override fun onInitializeAccessibilityNodeInfo(info: AccessibilityNodeInfo) {
        super.onInitializeAccessibilityNodeInfo(info)
        info.viewIdResourceName = "screen"
    }

    // Drawing

    /** Without a picture, it is an arrow. */
    fun show(pointer: Bitmap?, x: Int, y: Int) {
        this.pointer = pointer
        pointerX = x
        pointerY = y
        invalidate()
    }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        line.core.setWindow((w / density).toDouble(), (h / density).toDouble())
    }

    override fun onDraw(canvas: Canvas) {
        canvas.drawColor(Color.BLACK)
        val picture = line.picture ?: return
        val frame = line.core.frame()
        canvas.scale(density, density)
        canvas.translate(frame.x.toFloat(), frame.y.toFloat())
        val scale = frame.scale.toFloat()
        synchronized(picture) { canvas.drawBitmap(picture, null, whole.apply { set(0f, 0f, picture.width * scale, picture.height * scale) }, paint) }
        // A finger covers what it points at, so there is no need for this.
        if (!line.touchpad) return
        val at = line.core.pointer()
        canvas.translate((at.x * frame.scale).toFloat(), (at.y * frame.scale).toFloat())
        val shown = pointer
        if (shown == null) {
            if (isTv) canvas.scale(1.4f, 1.4f)
            canvas.drawPath(arrow, inside)
            canvas.drawPath(arrow, edge)
        } else {
            val size = maxOf(scale, 0.75f)
            canvas.scale(size, size)
            canvas.drawBitmap(shown, -pointerX.toFloat(), -pointerY.toFloat(), paint)
        }
    }

    // Fingers and mice

    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(event: MotionEvent): Boolean {
        val place = event.actionIndex
        if (event.getToolType(place) == MotionEvent.TOOL_TYPE_MOUSE) {
            requestFocus()
            if (event.actionMasked == MotionEvent.ACTION_CANCEL) line.send(line.core.press(0u)) else point(event)
            return true
        }
        val x = { at: Int -> (event.getX(at) / density).toDouble() }
        val y = { at: Int -> (event.getY(at) / density).toDouble() }
        val finger = event.getPointerId(place).toLong()
        when (event.actionMasked) {
            MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                removeCallbacks(hold)
                if (line.fingers.down(finger, x(place), y(place))) postDelayed(hold, 450)
            }
            MotionEvent.ACTION_MOVE -> for (one in 0 until event.pointerCount) line.send(line.fingers.moved(event.getPointerId(one).toLong(), x(one), y(one)))
            MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                removeCallbacks(hold)
                line.send(line.fingers.up(finger))
            }
            MotionEvent.ACTION_CANCEL -> {
                removeCallbacks(hold)
                for (one in 0 until event.pointerCount) line.send(line.fingers.cancel(event.getPointerId(one).toLong()))
                line.send(line.core.press(0u))
            }
        }
        return true
    }

    override fun onHoverEvent(event: MotionEvent): Boolean {
        if (event.actionMasked == MotionEvent.ACTION_HOVER_MOVE) point(event)
        return true
    }

    private fun point(event: MotionEvent) {
        val has = { button: Int -> event.buttonState and button != 0 }
        val buttons = (if (has(MotionEvent.BUTTON_PRIMARY)) 1 else 0) + (if (has(MotionEvent.BUTTON_TERTIARY)) 2 else 0) + (if (has(MotionEvent.BUTTON_SECONDARY)) 4 else 0)
        line.send(line.core.pointAt((event.x / density).toDouble(), (event.y / density).toDouble(), buttons.toUByte()))
    }

    override fun onGenericMotionEvent(event: MotionEvent): Boolean {
        if (event.actionMasked != MotionEvent.ACTION_SCROLL) return super.onGenericMotionEvent(event)
        line.send(line.core.scroll(event.getAxisValue(MotionEvent.AXIS_HSCROLL) * 60.0, event.getAxisValue(MotionEvent.AXIS_VSCROLL) * -60.0))
        return true
    }

    // Keyboards and remotes

    override fun onCheckIsTextEditor() = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection =
        Typing(this, outAttrs, line::type) { line.press(Key("Backspace", "Backspace")) }

    /** The other device has its own help for typing. */
    override fun onKeyPreIme(keyCode: Int, event: KeyEvent) = !event.isFromRemote && follow(event, event.action == KeyEvent.ACTION_DOWN)

    override fun onKeyDown(keyCode: Int, event: KeyEvent) = follow(event, true) || super.onKeyDown(keyCode, event)

    override fun onKeyUp(keyCode: Int, event: KeyEvent) = follow(event, false) || super.onKeyUp(keyCode, event)

    override fun onWindowFocusChanged(hasWindowFocus: Boolean) {
        super.onWindowFocusChanged(hasWindowFocus)
        if (!hasWindowFocus) line.send(line.core.letGo())
    }

    private fun follow(event: KeyEvent, isDown: Boolean): Boolean {
        if (line.stage != ScreenLine.Stage.OPEN) return false
        if (event.isFromRemote) return followRemote(event, isDown)
        val code = KeyNames.code(event.keyCode) ?: return false
        // What was copied here has to be there first.
        if (isDown && event.keyCode == KeyEvent.KEYCODE_V && event.isCtrlPressed) line.bringCopied()
        val key = translateKey(Key(code, KeyNames.name(event.keyCode) ?: letter(event)), false, line.device.os)
        line.send(listOf(line.core.key(key, isDown)))
        return true
    }

    /** What the key types, also if it is part of a shortcut. */
    private fun letter(event: KeyEvent): String {
        val without = KeyEvent.META_CTRL_MASK or KeyEvent.META_META_MASK
        val typed = event.getUnicodeChar(event.metaState and without.inv()).takeIf { it > 0 } ?: event.getUnicodeChar(event.metaState and KeyEvent.META_SHIFT_MASK)
        return if (typed > 0) String(Character.toChars(typed)) else ""
    }

    private fun followRemote(event: KeyEvent, isDown: Boolean): Boolean {
        // The longer it is held, the faster it moves.
        val step = 6.0 + minOf(event.repeatCount, 20) * 2
        val move = { x: Double, y: Double -> if (isDown) line.send(line.core.moveBy(x, y, 0u)) }
        when (event.keyCode) {
            KeyEvent.KEYCODE_DPAD_LEFT -> move(-step, 0.0)
            KeyEvent.KEYCODE_DPAD_RIGHT -> move(step, 0.0)
            KeyEvent.KEYCODE_DPAD_UP -> move(0.0, -step)
            KeyEvent.KEYCODE_DPAD_DOWN -> move(0.0, step)
            KeyEvent.KEYCODE_DPAD_CENTER, KeyEvent.KEYCODE_ENTER -> if (event.repeatCount == 0) line.send(line.core.press(if (isDown) 1u else 0u))
            KeyEvent.KEYCODE_MENU, KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE -> if (isDown) onTools()
            else -> return false
        }
        return true
    }
}

/** The server knows keys by the names that browsers use. */
private object KeyNames {
    fun code(key: Int): String? = when (key) {
        in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z -> "Key${'A' + (key - KeyEvent.KEYCODE_A)}"
        in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 -> "Digit${key - KeyEvent.KEYCODE_0}"
        in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> "F${key - KeyEvent.KEYCODE_F1 + 1}"
        in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 -> "Numpad${key - KeyEvent.KEYCODE_NUMPAD_0}"
        else -> silent[key] ?: letters[key]
    }

    /** For keys that don't type a letter. */
    fun name(key: Int): String? = when (key) {
        in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12 -> code(key)
        KeyEvent.KEYCODE_SPACE -> " "
        KeyEvent.KEYCODE_NUMPAD_ENTER -> "Enter"
        else -> silent[key]?.let { if (it.startsWith("Arrow")) it else it.removeSuffix("Left").removeSuffix("Right") }
    }

    private val silent = mapOf(
        KeyEvent.KEYCODE_ENTER to "Enter", KeyEvent.KEYCODE_ESCAPE to "Escape", KeyEvent.KEYCODE_DEL to "Backspace", KeyEvent.KEYCODE_TAB to "Tab",
        KeyEvent.KEYCODE_CAPS_LOCK to "CapsLock", KeyEvent.KEYCODE_INSERT to "Insert", KeyEvent.KEYCODE_FORWARD_DEL to "Delete",
        KeyEvent.KEYCODE_MOVE_HOME to "Home", KeyEvent.KEYCODE_MOVE_END to "End", KeyEvent.KEYCODE_PAGE_UP to "PageUp", KeyEvent.KEYCODE_PAGE_DOWN to "PageDown",
        KeyEvent.KEYCODE_DPAD_UP to "ArrowUp", KeyEvent.KEYCODE_DPAD_DOWN to "ArrowDown", KeyEvent.KEYCODE_DPAD_LEFT to "ArrowLeft",
        KeyEvent.KEYCODE_DPAD_RIGHT to "ArrowRight", KeyEvent.KEYCODE_CTRL_LEFT to "ControlLeft", KeyEvent.KEYCODE_CTRL_RIGHT to "ControlRight",
        KeyEvent.KEYCODE_SHIFT_LEFT to "ShiftLeft", KeyEvent.KEYCODE_SHIFT_RIGHT to "ShiftRight", KeyEvent.KEYCODE_ALT_LEFT to "AltLeft",
        KeyEvent.KEYCODE_ALT_RIGHT to "AltRight", KeyEvent.KEYCODE_META_LEFT to "MetaLeft", KeyEvent.KEYCODE_META_RIGHT to "MetaRight",
    )

    private val letters = mapOf(
        KeyEvent.KEYCODE_SPACE to "Space", KeyEvent.KEYCODE_MINUS to "Minus", KeyEvent.KEYCODE_EQUALS to "Equal", KeyEvent.KEYCODE_LEFT_BRACKET to "BracketLeft",
        KeyEvent.KEYCODE_RIGHT_BRACKET to "BracketRight", KeyEvent.KEYCODE_BACKSLASH to "Backslash", KeyEvent.KEYCODE_SEMICOLON to "Semicolon",
        KeyEvent.KEYCODE_APOSTROPHE to "Quote", KeyEvent.KEYCODE_GRAVE to "Backquote", KeyEvent.KEYCODE_COMMA to "Comma", KeyEvent.KEYCODE_PERIOD to "Period",
        KeyEvent.KEYCODE_SLASH to "Slash", KeyEvent.KEYCODE_NUMPAD_DIVIDE to "NumpadDivide", KeyEvent.KEYCODE_NUMPAD_MULTIPLY to "NumpadMultiply",
        KeyEvent.KEYCODE_NUMPAD_SUBTRACT to "NumpadSubtract", KeyEvent.KEYCODE_NUMPAD_ADD to "NumpadAdd", KeyEvent.KEYCODE_NUMPAD_DOT to "NumpadDecimal",
        KeyEvent.KEYCODE_NUMPAD_ENTER to "NumpadEnter",
        // What some keyboards have as keys of their own.
        KeyEvent.KEYCODE_AT to "Digit2", KeyEvent.KEYCODE_POUND to "Digit3", KeyEvent.KEYCODE_STAR to "Digit8", KeyEvent.KEYCODE_PLUS to "Equal",
    )
}
