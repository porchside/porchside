package io.github.porchside.terminal

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.KeyboardLeavesToo
import io.github.porchside.core.Device
import io.github.porchside.core.Held
import io.github.porchside.core.TerminalKey
import io.github.porchside.look.Field
import io.github.porchside.look.MainButton
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import io.github.porchside.look.night

@Composable
fun TerminalPage(home: Home, device: Device) {
    val scope = rememberCoroutineScope()
    val line = remember { TerminalLine(home.server, device, scope) }
    var view by remember { mutableStateOf<TerminalView?>(null) }
    DisposableEffect(line) { onDispose { line.close() } }
    KeyboardLeavesToo()
    Column(Modifier.fillMaxSize().background(colours.surface).safeDrawingPadding().imePadding()) {
        Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
            if (!isTv) SignButton(R.drawable.sign_x, "Close", onClick = home::back)
            Text(device.name, Modifier.weight(1f).padding(8.dp), colours.ink, style = Words.card, maxLines = 1)
            if (!isTv) SignButton(R.drawable.sign_clipboard_paste, "Paste") { view?.paste() }
        }
        Box(Modifier.weight(1f).fillMaxWidth().background(night.ground), Alignment.Center) {
            AndroidView(
                { TerminalView(it, line).also { made -> view = made } }, Modifier.fillMaxSize().padding(start = 8.dp, top = 6.dp, end = 8.dp),
                update = {
                    line.version
                    it.refresh(line.isOpen)
                },
            )
            if (line.ended.isNotEmpty()) {
                Column(
                    Modifier.widthIn(max = 380.dp).padding(20.dp).background(colours.raised, Space.card).padding(22.dp),
                    Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally,
                ) {
                    Text(line.ended, color = colours.ink, textAlign = TextAlign.Center)
                    MainButton("Open again") { line.open() }
                }
            } else if (!line.isOpen) {
                CircularProgressIndicator()
            }
        }
        Keys(line)
    }
}

private val special = listOf(
    "Esc" to TerminalKey.ESCAPE, "Tab" to TerminalKey.TAB, "↑" to TerminalKey.UP, "↓" to TerminalKey.DOWN,
    "←" to TerminalKey.LEFT, "→" to TerminalKey.RIGHT,
)

@Composable
private fun Keys(line: TerminalLine) = Row(
    Modifier.fillMaxWidth().background(colours.surface).horizontalScroll(rememberScrollState()).padding(7.dp),
    Arrangement.spacedBy(6.dp), Alignment.CenterVertically,
) {
    if (isTv) {
        var command by remember { mutableStateOf("") }
        Field("Type a command", command, Modifier.width(360.dp), tag = "command", first = true, onDone = {
            line.type(command, TerminalLine.NOTHING)
            line.press(TerminalKey.ENTER)
            command = ""
        }) { command = it }
        KeyCap("Ctrl C") { line.type("c", Held(shift = false, alt = false, control = true)) }
    } else {
        KeyCap("Ctrl", line.held.control) { line.held = line.held.copy(control = !line.held.control) }
        KeyCap("Alt", line.held.alt) { line.held = line.held.copy(alt = !line.held.alt) }
    }
    for ((name, key) in special) KeyCap(name) { line.press(key) }
    if (!isTv) {
        for (letter in listOf("|", "/", "~", "-")) KeyCap(letter) { line.type(letter) }
        KeyCap("PgUp") { line.press(TerminalKey.PAGE_UP) }
        KeyCap("PgDn") { line.press(TerminalKey.PAGE_DOWN) }
    }
}

/** A key above the keyboard. */
@Composable
fun KeyCap(name: String, isHeld: Boolean = false, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    Box(
        Modifier.clip(Space.small).background(if (isHeld || isFocused) colours.lamp else colours.hairline)
            .clickable(source, ripple(), onClick = onClick).defaultMinSize(48.dp, 44.dp).padding(horizontal = 8.dp)
            .semantics { selected = isHeld },
        Alignment.Center,
    ) { Text(name, color = if (isHeld || isFocused) Color.Black else colours.ink, style = Words.code) }
}
