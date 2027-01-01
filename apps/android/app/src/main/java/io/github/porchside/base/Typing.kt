package io.github.porchside.base

import android.app.Activity
import android.text.InputType
import android.view.InputDevice
import android.view.KeyEvent
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import androidx.activity.compose.LocalActivity
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.core.content.getSystemService
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import io.github.porchside.look.isTv

/** Passes on what the keyboard on the screen types, and nothing that it only guesses. */
class Typing(view: View, about: EditorInfo, private val onText: (String) -> Unit, private val onBackspace: () -> Unit) : BaseInputConnection(view, true) {
    init {
        // Keyboards neither learn nor correct what goes into such a field.
        about.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_VISIBLE_PASSWORD or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        about.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_FULLSCREEN or EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
    }

    override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
        super.commitText(text, newCursorPosition)
        return pass()
    }

    override fun finishComposingText(): Boolean {
        super.finishComposingText()
        return pass()
    }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        repeat(beforeLength) { onBackspace() }
        return true
    }

    private fun pass(): Boolean {
        val typed = editable ?: return true
        if (typed.isNotEmpty()) onText(typed.toString())
        typed.clear()
        return true
    }
}

fun View.showKeyboard(show: Boolean = true) {
    requestFocus()
    val bars = WindowCompat.getInsetsController((context as Activity).window, this)
    if (show) bars.show(WindowInsetsCompat.Type.ime()) else bars.hide(WindowInsetsCompat.Type.ime())
}

/** The keyboard goes away together with the page it was for. */
@Composable
fun KeyboardLeavesToo() {
    val window = LocalActivity.current!!.window
    DisposableEffect(window) { onDispose { WindowCompat.getInsetsController(window, window.decorView).hide(WindowInsetsCompat.Type.ime()) } }
}

val View.hasKeyboard get() = ViewCompat.getRootWindowInsets(this)?.isVisible(WindowInsetsCompat.Type.ime()) == true

/** Languages that are typed with the help of the keyboard's app, even on a real keyboard. */
private val withHelp = setOf("am", "hi", "ja", "ko", "th", "vi", "yue", "zh")

/**
 * Whether the keys of a real keyboard can skip the keyboard's app. It keeps
 * some of them for a moment and lets others through, which mixes up letters.
 */
val View.needsNoHelp: Boolean
    get() = context.getSystemService<InputMethodManager>()?.currentInputMethodSubtype?.languageTag?.substringBefore('-') !in withHelp

/** A TV's remote sends arrows too, but it isn't a keyboard. */
val KeyEvent.isFromRemote get() = isTv && device?.keyboardType != InputDevice.KEYBOARD_TYPE_ALPHABETIC
