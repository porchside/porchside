package io.github.porchside.pages

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.Route
import io.github.porchside.base.shape
import io.github.porchside.base.system
import io.github.porchside.base.takesFiles
import io.github.porchside.core.Access
import io.github.porchside.core.Device
import io.github.porchside.core.FileAccess
import io.github.porchside.core.PersonAccess
import io.github.porchside.core.User
import io.github.porchside.core.deviceShapes
import io.github.porchside.core.shapeName
import io.github.porchside.look.Action
import io.github.porchside.look.Card
import io.github.porchside.look.Choose
import io.github.porchside.look.Confirm
import io.github.porchside.look.DeviceArt
import io.github.porchside.look.Field
import io.github.porchside.look.Heading
import io.github.porchside.look.MenuButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Nothing
import io.github.porchside.look.Paper
import io.github.porchside.look.Problem
import io.github.porchside.look.Sign
import io.github.porchside.look.Space
import io.github.porchside.look.Tile
import io.github.porchside.look.Toggle
import io.github.porchside.look.Words
import io.github.porchside.look.WorkButton
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

private enum class Over { EDIT, PEOPLE, REMOVE }

@Composable
fun DevicePage(home: Home, id: Long) {
    val device = home.device(id)
    var over by remember { mutableStateOf<Over?>(null) }
    GridPage(device?.name ?: "Device", home::back, 160.dp, home::loadDevices, {
        if (home.user.isAdmin && device != null) {
            MenuButton(
                R.drawable.sign_ellipsis_vertical, "More",
                listOf(
                    Action("Edit", R.drawable.sign_pencil) { over = Over.EDIT },
                    Action("Who can use it", R.drawable.sign_users) { over = Over.PEOPLE },
                    Action("Remove", R.drawable.sign_trash_2, danger = true) { over = Over.REMOVE },
                ),
            )
        }
    }) {
        if (device == null) {
            wide { if (home.devices != null) Nothing("This device isn't here any more", "Someone removed it, or stopped sharing it with you.") }
            return@GridPage
        }
        wide {
            val look = Modifier.fillMaxWidth().clip(Space.card).background(colours.surface).border(1.dp, colours.hairline, Space.card)
            val words = @Composable {
                Column(Modifier.padding(18.dp)) {
                    Text(device.name, style = Words.page)
                    Muted("${device.system}. ${device.username} at ${device.host}")
                }
            }
            // A TV is wide and not high, and everything below has to be seen as well.
            if (isTv) {
                Row(look, verticalAlignment = Alignment.CenterVertically) {
                    DeviceArt(device.shape, Modifier.background(colours.backdrop).padding(26.dp, 14.dp, 26.dp).height(130.dp), device.online)
                    words()
                }
            } else {
                Column(look) {
                    Column(Modifier.fillMaxWidth().background(colours.backdrop).padding(top = 14.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                        DeviceArt(device.shape, Modifier.heightIn(max = 170.dp), device.online)
                    }
                    words()
                }
            }
        }
        items(device.uses(home), { it.name }) { use ->
            Tile({ use.open(home, device) }, Modifier.fillMaxWidth().heightIn(min = 128.dp).testTag("use ${use.title}"), spot = use.name) {
                Column(Modifier.padding(16.dp)) {
                    Sign(use.sign, size = 28.dp, tint = colours.leaf)
                    Text(use.title, Modifier.padding(top = 12.dp), style = Words.card)
                    Muted(
                        when (use) {
                            Use.FILES -> if (device.takesFiles) "Open, send, copy and move" else "Open and download"
                            Use.SCREEN -> "As if you sat in front of it"
                            Use.TERMINAL -> "Run commands"
                            Use.MOVIES -> "${home.filmsOn(device)} on this device"
                        },
                        small = true,
                    )
                }
            }
        }
    }
    if (device == null) return
    when (over) {
        Over.EDIT -> EditDevice(home, device) { over = null }
        Over.PEOPLE -> DevicePeople(home, device) { over = null }
        Over.REMOVE -> Confirm(
            "Remove ${device.name}?",
            "Its movies and everyone's access disappear from Porchside, and Porchside can't sign in to it any more. Your files on it stay.",
            onClose = { over = null },
        ) {
            home.attempt {
                val isForgotten = home.server.removeDevice(id)
                if (!isForgotten) home.say("It's removed here. It was off, so it still knows Porchside's key.")
                // It takes a while if the device is off, and someone may be somewhere else by then.
                if (home.path.lastOrNull() == Route.DevicePage(id)) home.back()
                home.loadDevices()
                home.loadFilms()
            }
        }
        null -> {}
    }
}

/** What a device is called and looks like. */
@Composable
private fun EditDevice(home: Home, device: Device, onClose: () -> Unit) = Paper("Edit ${device.name}", onClose) {
    var looks by remember { mutableStateOf(Looks(device.name, device.shape, device.group)) }
    LooksForm(looks) { looks = it }
    WorkButton(home, "Save", enabled = looks.name.isNotEmpty()) {
        home.server.editDevice(device.id, looks.name, looks.icon, looks.group)
        home.loadDevices()
        onClose()
    }
}

data class Looks(val name: String, val icon: String, val group: String)

@OptIn(ExperimentalLayoutApi::class)
@Composable
fun LooksForm(looks: Looks, onChange: (Looks) -> Unit) {
    Field("Name", looks.name, tag = "device name") { onChange(looks.copy(name = it)) }
    Text("Looks like", style = Words.card)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (shape in remember { deviceShapes() }) {
            val isChosen = looks.icon == shape
            Tile({ onChange(looks.copy(icon = shape)) }, Modifier.width(96.dp), chosen = isChosen, shape = Space.small) {
                Column(Modifier.fillMaxWidth().padding(8.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                    DeviceArt(shape, on = isChosen)
                    Text(shapeName(shape), style = Words.small, maxLines = 1)
                }
            }
        }
    }
    Field("Group", looks.group, hint = "Such as Home or Work. Leave it empty if you don't need groups.", last = true) { onChange(looks.copy(group = it)) }
}

/** What everyone may do on a device. */
@Composable
private fun DevicePeople(home: Home, device: Device, onClose: () -> Unit) = Paper("Who can use ${device.name}", onClose) {
    var people by remember { mutableStateOf<List<PersonAccess>?>(null) }
    var problem by remember { mutableStateOf("") }
    val turn = remember { Mutex() }
    var unsent by remember { mutableIntStateOf(0) }
    var isWrong by remember { mutableStateOf(false) }
    val load = suspend {
        try {
            people = home.server.deviceAccess(device.id)
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            people = null
            problem = home.wordsFor(error)
        }
    }
    LaunchedEffect(Unit) { load() }
    Muted("Admins can always use every device.")
    Problem(problem)
    val all = people
    if (all == null) {
        if (problem.isEmpty()) CircularProgressIndicator()
    } else if (all.isEmpty()) {
        Text("There's nobody else yet. Add people in Settings.")
    }
    for (one in all.orEmpty()) {
        PersonCard(device, one.person, one.access) { access ->
            people = people?.map { if (it.person.id == one.person.id) PersonAccess(one.person, access) else it }
            unsent++
            home.scope.launch {
                // One after the other. If one didn't work, what is true is shown again after the last.
                turn.withLock { if (!home.trying { home.server.setDeviceAccess(device.id, one.person.id, access) }) isWrong = true }
                if (--unsent == 0 && isWrong) {
                    isWrong = false
                    load()
                }
            }
        }
    }
}

@Composable
private fun PersonCard(device: Device, person: User, access: Access, onChange: (Access) -> Unit) = Card {
    var folder by remember(access.folder) { mutableStateOf(access.folder) }
    val save by rememberUpdatedState({ if (folder != access.folder) onChange(access.copy(folder = folder)) })
    DisposableEffect(Unit) { onDispose { save() } }
    Heading(person.name)
    Choose(listOf(FileAccess.NOTHING to "No files", FileAccess.READ to "Open", FileAccess.WRITE to "Change"), access.files) { onChange(access.copy(files = it)) }
    Muted(
        when (access.files) {
            FileAccess.NOTHING -> "No access to files"
            FileAccess.READ -> "Open and download"
            FileAccess.WRITE -> "Also send, change and delete"
        },
        small = true,
    )
    if (access.files != FileAccess.NOTHING) {
        Field("Only inside this folder", folder, hint = "Leave it empty for every folder.", onDone = { save() }) { folder = it }
    }
    Toggle("Can use the terminal", access.terminal) { onChange(access.copy(terminal = it)) }
    Toggle("Can use the screen", access.screen) { onChange(access.copy(screen = it)) }
    val warning = when {
        access.terminal -> "With the terminal, ${person.name} can reach everything ${device.username} can on this device, including files outside the folder above."
        access.screen -> "With the screen, ${person.name} can do everything that the account they sign in with can, including with files outside the folder above."
        access.files == FileAccess.WRITE -> {
            val all = if (access.folder.isEmpty()) "Someone who can change every file can also change how the device works. " else ""
            all + "Choose a folder that only has what you share. A home folder has hidden files that decide who can sign in to the device."
        }
        else -> ""
    }
    if (warning.isNotEmpty()) Muted(warning, small = true)
}
