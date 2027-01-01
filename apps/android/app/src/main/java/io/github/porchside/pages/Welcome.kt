package io.github.porchside.pages

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.ime
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.porchside.base.Connection
import io.github.porchside.base.Door
import io.github.porchside.base.isRefusal
import io.github.porchside.base.rememberNearby
import io.github.porchside.base.words
import io.github.porchside.core.Code
import io.github.porchside.core.Found
import io.github.porchside.core.Server
import io.github.porchside.core.findServer
import io.github.porchside.core.isExposed
import io.github.porchside.look.DeviceArt
import io.github.porchside.look.Field
import io.github.porchside.look.Logo
import io.github.porchside.look.MainButton
import io.github.porchside.look.Muted
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Problem
import io.github.porchside.look.Space
import io.github.porchside.look.Squares
import io.github.porchside.look.Toggle
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** Finds the server and signs someone in. */
@Composable
fun Welcome(door: Door) {
    var found by remember { mutableStateOf<Found?>(null) }
    var hasPassword by remember { mutableStateOf(false) }
    val here = found
    BackHandler(here != null) { if (hasPassword) hasPassword = false else found = null }
    if (isTv) {
        Row(
            Modifier.fillMaxSize().padding(48.dp).imePadding(), Arrangement.spacedBy(48.dp), Alignment.CenterVertically,
        ) {
            if (here != null && !hasPassword) {
                TvSignIn(door, here, { hasPassword = true }) { found = null }
            } else {
                Column(Modifier.weight(1f).verticalScroll(rememberScrollState()), Arrangement.spacedBy(16.dp)) {
                    Logo(40.dp)
                    if (here == null) FindServer(door) { found = it } else SignIn(door, here) { hasPassword = false }
                }
                Devices(Modifier.weight(1f))
            }
        }
        return
    }
    Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).safeDrawingPadding().imePadding(), Alignment.TopCenter) {
        Column(Modifier.widthIn(max = 480.dp).padding(22.dp), Arrangement.spacedBy(20.dp)) {
            Logo(40.dp, Modifier.padding(top = 12.dp))
            // A phone has no room for it next to a keyboard.
            val isTyping = WindowInsets.ime.getBottom(LocalDensity.current) > 0 && LocalWindowInfo.current.containerDpSize.height < 1000.dp
            AnimatedVisibility(!isTyping) { Devices(Modifier.heightIn(max = 190.dp)) }
            if (here == null) FindServer(door) { found = it } else SignIn(door, here) { found = null }
        }
    }
}

@Composable
private fun Devices(modifier: Modifier = Modifier) = Row(
    modifier.fillMaxWidth().background(colours.backdrop, Space.card).padding(18.dp), Arrangement.spacedBy(14.dp),
) {
    Column(Modifier.weight(1f), Arrangement.spacedBy(10.dp)) {
        DeviceArt("server", Modifier.weight(1f, fill = false))
        DeviceArt("desktop", Modifier.weight(1f, fill = false), on = false)
    }
    Column(Modifier.weight(1f).offset(y = 10.dp), Arrangement.spacedBy(10.dp)) {
        DeviceArt("laptop", Modifier.weight(1f, fill = false))
        DeviceArt("mini", Modifier.weight(1f, fill = false))
    }
}

/** The first step: where is it? */
@Composable
private fun FindServer(door: Door, onFound: (Found) -> Unit) {
    var address by rememberSaveable { mutableStateOf(door.lastAddress) }
    var problem by remember { mutableStateOf("") }
    var isLooking by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val nearby = rememberNearby()
    val find = {
        if (!isLooking && address.isNotEmpty()) {
            isLooking = true
            problem = ""
            door.reason = ""
            scope.launch {
                try {
                    onFound(nearby.reach(address) { findServer(address, Connection) })
                } catch (error: Exception) {
                    if (error is CancellationException) throw error
                    problem = error.words
                }
                isLooking = false
            }
        }
    }
    Text("Where is your Porchside?", style = Words.page)
    Muted("Type the address that you open it with in a browser.")
    Field("home.example.com", address, type = KeyboardType.Uri, tag = "address", onDone = { find() }) { address = it }
    Problem(problem.ifEmpty { door.reason })
    MainButton(if (isLooking) "Looking for it…" else "Find it", enabled = !isLooking && address.isNotEmpty()) { find() }
    if (!isTv) {
        Muted("Or point this phone's camera at the picture in Porchside on another screen, under Settings, Phones and TVs.", small = true)
    }
}

/** The second step, with a name and a password. */
@Composable
private fun SignIn(door: Door, found: Found, onBack: () -> Unit) {
    val isNew = found.status.setupNeeded
    val exposed = remember(found) { isExposed(found.address) }
    var code by remember { mutableStateOf("") }
    var name by rememberSaveable { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var problem by remember { mutableStateOf("") }
    var isBusy by remember { mutableStateOf(false) }
    var isSure by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val canEnter = !isBusy && name.isNotEmpty() && password.isNotEmpty() && (isSure || !exposed)
    val enter = {
        if (canEnter) {
            isBusy = true
            problem = ""
            scope.launch {
                val server = Server(found.address, null, Connection)
                try {
                    val user = if (isNew) server.setUp(code, name, password, door.deviceName) else server.signIn(name, password, door.deviceName)
                    door.enter(server, user)
                } catch (error: Exception) {
                    if (error is CancellationException) throw error
                    problem = error.words
                    // Nobody can see what is wrong with it, so it is typed anew.
                    if (!isNew && error.isRefusal) password = ""
                }
                isBusy = false
            }
        }
    }
    Text(if (isNew) "Make this place yours" else "Welcome back", style = Words.page)
    PlainButton(found.address, onClick = onBack)
    if (isNew) {
        Muted("Create the first account. It can add devices and invite other people.")
        Field("Setup code", code, hint = "It's at the end of the link in the server's log.") { code = it }
    }
    Field("Name", name, tag = "name") { name = it }
    Field(
        "Password", password, hint = if (isNew) "At least 10 characters. A few words in a row work well." else "",
        secret = true, tag = "password", onDone = { enter() },
    ) { password = it }
    if (exposed) Toggle("This address isn't protected, so others on the way could read your password. Send it anyway.", isSure) { isSure = it }
    Problem(problem)
    MainButton(if (isNew) "Create account" else "Sign in", enabled = canEnter) { enter() }
}

/** The second step on a TV, where typing a password is no fun. */
@Composable
private fun TvSignIn(door: Door, found: Found, onPassword: () -> Unit, onBack: () -> Unit) {
    var code by remember { mutableStateOf<Code?>(null) }
    var problem by remember { mutableStateOf("") }
    var round by remember { mutableIntStateOf(0) }
    var isSure by remember { mutableStateOf(!isExposed(found.address)) }
    LaunchedEffect(round, isSure) {
        if (!isSure) return@LaunchedEffect
        problem = ""
        val server = Server(found.address, null, Connection)
        try {
            // Shows a code, and a new one when it is too old.
            while (true) {
                val asked = server.askForCode(door.deviceName)
                code = asked
                repeat((asked.seconds.toInt() - 5) / 2) {
                    delay(2_000)
                    server.finishCode(asked.secret)?.let { return@LaunchedEffect door.enter(server, it) }
                }
            }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            code = null
            problem = error.words
        }
    }
    Row(Modifier.fillMaxSize(), Arrangement.spacedBy(48.dp), Alignment.CenterVertically) {
        Column(Modifier.weight(1f), Arrangement.spacedBy(16.dp)) {
            Logo(34.dp)
            Text("Sign in with your phone", style = Words.page)
            val shown = code
            if (!isSure) {
                Text("This address isn't protected, so others on the way could take over the sign-in and read what you do.")
                MainButton("Go on anyway") { isSure = true }
            } else if (shown != null) {
                Muted("Point its camera at the picture. Or open Porchside anywhere, then Settings, Phones and TVs, Add a TV, and type this code:")
                Text(shown.code, Modifier.testTag("code"), style = Words.code.copy(fontSize = 40.sp, lineHeight = 48.sp))
            } else if (problem.isEmpty()) {
                CircularProgressIndicator()
            }
            Problem(problem)
            if (problem.isNotEmpty()) PlainButton("Try again") { round++ }
            Row {
                PlainButton("Use a password instead", onClick = onPassword)
                PlainButton("Another address", onClick = onBack)
            }
        }
        code?.let { Squares(it.squares, Modifier.size(280.dp)) }
    }
}
