package io.github.porchside.screen

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.KeyboardLeavesToo
import io.github.porchside.base.hasKeyboard
import io.github.porchside.base.showKeyboard
import io.github.porchside.core.Device
import io.github.porchside.core.Key
import io.github.porchside.core.ScreenNeeds
import io.github.porchside.films.FillScreen
import io.github.porchside.look.Action
import io.github.porchside.look.Choose
import io.github.porchside.look.Field
import io.github.porchside.look.Heading
import io.github.porchside.look.MainButton
import io.github.porchside.look.MenuButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Problem
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import io.github.porchside.terminal.KeyCap

private val special = listOf(
    "Esc" to "Escape", "Tab" to "Tab", "Del" to "Delete", "↑" to "ArrowUp", "↓" to "ArrowDown", "←" to "ArrowLeft", "→" to "ArrowRight",
).map { (name, key) -> name to Key(key, key) }

private fun ScreenLine.ctrlAltDel() = press(Key("ControlLeft", "Control"), Key("AltLeft", "Alt"), Key("Delete", "Delete"))

/** Someone else's screen, as if you sat in front of it. */
@Composable
fun ScreenPage(home: Home, device: Device) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val line = remember { ScreenLine(context, home, device, scope) }
    var hasTools by remember { mutableStateOf(false) }
    val isOpen = line.stage == ScreenLine.Stage.OPEN
    FillScreen()
    LaunchedEffect(line) { line.look() }
    LaunchedEffect(isOpen, hasTools) { if (isOpen && !hasTools) line.surface?.requestFocus() }
    DisposableEffect(line) { onDispose { line.close() } }
    KeyboardLeavesToo()
    // Few remotes have more buttons than this one.
    BackHandler(isTv && isOpen) { hasTools = true }

    Column(Modifier.fillMaxSize().background(Color.Black).then(if (isTv) Modifier else Modifier.safeDrawingPadding().imePadding())) {
        if (!isTv) Bar(home, line)
        Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
            AndroidView(
                { ScreenView(it, line) { hasTools = true }.also { made -> line.surface = made } }, Modifier.fillMaxSize(),
                // It would keep a remote from getting to what is in front of it.
                update = {
                    it.isFocusableInTouchMode = isOpen
                    it.isFocusable = isOpen
                },
            )
            when (line.stage) {
                ScreenLine.Stage.OPEN -> {}
                ScreenLine.Stage.LOOKING, ScreenLine.Stage.OPENING -> Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(14.dp)) {
                    CircularProgressIndicator()
                    Muted(if (line.stage == ScreenLine.Stage.LOOKING) "Looking for the screen" else "Opening the screen of ${device.name}")
                }
                ScreenLine.Stage.ENDED -> Sheet(home) {
                    Text(line.problem)
                    MainButton("Open again") { line.look() }
                }
                ScreenLine.Stage.ASKING -> Sheet(home) { if (line.way != null) SignIn(line) else Help(line) }
            }
        }
        if (isOpen && !isTv) Keys(line)
    }
    if (hasTools) Tools(home, line) { hasTools = false }
}

@Composable
private fun Bar(home: Home, line: ScreenLine) = Row(
    Modifier.fillMaxWidth().background(colours.surface).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically,
) {
    SignButton(R.drawable.sign_x, "Close", onClick = home::back)
    Text(line.device.name, Modifier.weight(1f).padding(horizontal = 6.dp), colours.ink, style = Words.card, maxLines = 1)
    if (line.stage != ScreenLine.Stage.OPEN) return@Row
    val more = buildList {
        add(Action("Paste", R.drawable.sign_clipboard_paste, run = line::paste))
        if (line.device.os == "windows") add(Action("Ctrl Alt Del", R.drawable.sign_lock_open, run = line::ctrlAltDel))
    }
    MenuButton(R.drawable.sign_ellipsis_vertical, "More", more)
    SignButton(R.drawable.sign_mouse_pointer_2, "Move the pointer like on a touchpad", if (line.touchpad) colours.lamp else colours.ink, line::toggleTouchpad)
    SignButton(R.drawable.sign_keyboard, "Keyboard") { line.surface?.let { it.showKeyboard(!it.hasKeyboard) } }
}

@Composable
private fun Keys(line: ScreenLine) = Row(
    Modifier.fillMaxWidth().background(colours.surface).horizontalScroll(rememberScrollState()).padding(7.dp), Arrangement.spacedBy(6.dp),
) {
    for (name in line.holds) KeyCap(name, name in line.held) { line.hold(name) }
    for ((name, key) in special) KeyCap(name) { line.press(key) }
}

@Composable
private fun Sheet(home: Home, content: @Composable ColumnScope.() -> Unit) = Column(
    Modifier.verticalScroll(rememberScrollState()).padding(16.dp).widthIn(max = 480.dp).background(colours.surface, Space.card).padding(22.dp),
    Arrangement.spacedBy(14.dp),
) {
    content()
    if (isTv) PlainButton("Close", onClick = home::back)
}

@Composable
private fun ColumnScope.SignIn(line: ScreenLine) {
    val name = line.device.name
    val way = line.way ?: return
    val canOpen = way.needs == ScreenNeeds.NOTHING || line.password.isNotEmpty()
    Heading("Sign in to $name")
    Problem(line.problem)
    val ways = line.ways?.ways.orEmpty()
    if (ways.size > 1) {
        Choose(ways.map { it to if (it.kind == "rdp") "RDP" else if (it.port == 5900.toUShort()) "VNC" else "VNC, ${it.port}" }, way) { line.way = it }
        Muted(if (way.kind == "rdp") "Remote desktop" else "Screen sharing", small = true)
    }
    if (way.needs == ScreenNeeds.ACCOUNT) {
        Muted("With the name and password that you use on $name itself.")
        Field("Name on $name", line.username, tag = "screen name", first = isTv) { line.username = it }
    } else if (way.needs == ScreenNeeds.PASSWORD) {
        Muted("With the password that was chosen for sharing the screen of $name.")
    }
    if (way.needs != ScreenNeeds.NOTHING) {
        Field("Password", line.password, secret = true, tag = "screen password", first = isTv && way.needs == ScreenNeeds.PASSWORD, onDone = { if (canOpen) line.open() }) { line.password = it }
        Muted("Porchside passes it on and doesn't keep it.", small = true)
    }
    MainButton("Show the screen", enabled = canOpen) { line.open() }
}

@Composable
private fun ColumnScope.Help(line: ScreenLine) {
    val name = line.device.name
    if (line.problem.isNotEmpty()) {
        Problem(line.problem)
    } else if (line.ways?.blocked == true) {
        Heading("$name doesn't pass its screen on")
        Text("Its SSH server is set up to not pass anything on. Open the file sshd_config on it, change the line with AllowTcpForwarding to “AllowTcpForwarding local”, and restart the SSH server.")
    } else {
        Heading("Turn on screen sharing on $name")
        when (line.device.os) {
            "macos" -> Text("On the Mac, open System Settings, General and then Sharing. Turn on Screen Sharing there.")
            "windows" -> {
                Text("On the PC, open Settings, System and then Remote Desktop, and turn it on.")
                Text("Windows Home doesn't have this. Install a VNC server there instead, such as TightVNC, and let it accept connections from the PC itself.")
            }
            else -> {
                Text("With GNOME, open Settings, System and then Remote Desktop. With KDE Plasma 6.7 or newer, look for Remote Desktop in System Settings.")
                Text("Anything else works with a VNC server on port 5900, such as x11vnc, wayvnc or TigerVNC.")
            }
        }
        Muted("Nothing has to be opened in a firewall, because Porchside goes through SSH.", small = true)
    }
    MainButton("Look again") { line.look() }
}

/** What a remote can't do by itself. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Tools(home: Home, line: ScreenLine, onClose: () -> Unit) = Paper(line.device.name, onClose) {
    var text by remember { mutableStateOf("") }
    val act = { work: () -> Unit ->
        work()
        onClose()
    }
    Muted("Move the pointer with the remote, and press to click. The back button brings you here.")
    Field("Type something", text, onDone = {
        line.type(text)
        text = ""
    }) { text = it }
    val row = Arrangement.spacedBy(10.dp)
    FlowRow(horizontalArrangement = row, verticalArrangement = row) {
        KeyCap("Enter") { line.press(Key("Enter", "Enter")) }
        KeyCap("Backspace") { line.press(Key("Backspace", "Backspace")) }
        for ((name, key) in special.take(3)) KeyCap(name) { line.press(key) }
        for (name in line.holds) KeyCap(name, name in line.held) { line.hold(name) }
        if (line.device.os == "windows") KeyCap("Ctrl Alt Del") { line.ctrlAltDel() }
    }
    FlowRow(horizontalArrangement = row, verticalArrangement = row) {
        KeyCap("Right click") { act { line.send(line.core.click(4u)) } }
        KeyCap("Double click") { act { line.send(line.core.click(1u) + line.core.click(1u)) } }
        KeyCap("Scroll up") { line.send(line.core.scroll(0.0, -240.0)) }
        KeyCap("Scroll down") { line.send(line.core.scroll(0.0, 240.0)) }
    }
    MainButton("Back to the screen", onClick = onClose)
    PlainButton("Close the screen", danger = true) { act(home::back) }
}
