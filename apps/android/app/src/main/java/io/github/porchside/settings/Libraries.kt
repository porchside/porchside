package io.github.porchside.settings

import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.core.MediaLibrary
import io.github.porchside.core.LibraryKind
import io.github.porchside.core.Sharing
import io.github.porchside.core.User
import io.github.porchside.files.DeviceChoice
import io.github.porchside.files.FolderPicker
import io.github.porchside.look.Card
import io.github.porchside.look.Choose
import io.github.porchside.look.Field
import io.github.porchside.look.MainButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Toggle
import io.github.porchside.look.Words
import io.github.porchside.look.WorkButton
import io.github.porchside.look.colours

/** The folders that movies come from. */
@Composable
fun Libraries(home: Home) {
    var libraries by remember { mutableStateOf<List<MediaLibrary>>(emptyList()) }
    var scanning by remember { mutableStateOf<Long?>(null) }
    var sharing by remember { mutableStateOf<MediaLibrary?>(null) }
    var isAdding by remember { mutableStateOf(false) }
    val load = suspend { libraries = home.server.libraries() }
    val scan: (MediaLibrary) -> Unit = { library ->
        scanning = library.id
        home.attempt {
            try {
                val found = home.server.scanLibrary(library.id)
                home.say("${library.name}: $found found")
                load()
                home.loadFilms()
            } finally {
                scanning = null
            }
        }
    }
    PartFrame(home, Part.LIBRARIES, "Folders with movies or shows, on any device. Only you can see a new one until you share it.", load, {
        if (home.devices.isNullOrEmpty()) Text("Add a device first, then choose a folder on it.") else MainButton("Add a folder") { isAdding = true }
    }) {
        items(libraries, { it.id }) { library ->
            Card {
                Text(library.name, style = Words.card)
                Muted("${library.items} ${if (library.kind == LibraryKind.SHOWS) "episodes" else "movies"} on ${library.device}", small = true)
                Text(library.path, color = colours.muted, style = Words.code)
                Row(verticalAlignment = Alignment.CenterVertically) {
                    PlainButton(if (scanning == library.id) "Scanning…" else "Scan", enabled = scanning == null, sign = R.drawable.sign_refresh_cw) { scan(library) }
                    PlainButton("Share", sign = R.drawable.sign_users) { sharing = library }
                    Spacer(Modifier.weight(1f))
                    RemoveButton(
                        home, "Remove ${library.name}", "Remove ${library.name}?",
                        "It disappears from Movies for everyone. The files on the device aren't touched.",
                    ) {
                        home.server.removeLibrary(library.id)
                        load()
                        home.loadFilms()
                    }
                }
            }
        }
    }
    if (isAdding) AddLibrary(home, load) { isAdding = false }
    sharing?.let { ShareLibrary(home, it) { sharing = null } }
}

@Composable
private fun AddLibrary(home: Home, onAdded: suspend () -> Unit, onClose: () -> Unit) = Paper("Add a folder", onClose) {
    var device by remember { mutableStateOf<Long?>(null) }
    var kind by remember { mutableStateOf(LibraryKind.MOVIES) }
    var path by remember { mutableStateOf("") }
    var name by remember { mutableStateOf("") }
    Text("Device", style = Words.card)
    DeviceChoice(home.devices.orEmpty(), device, "on") {
        device = it
        path = ""
    }
    Text("What's in it", style = Words.card)
    Choose(listOf(LibraryKind.MOVIES to "Movies", LibraryKind.SHOWS to "Shows"), kind) { kind = it }
    device?.let { there ->
        FolderPicker(home, there, path) { path = it }
        Field("Name", name, hint = "Leave it empty for the folder's own name.", last = true) { name = it }
        WorkButton(home, "Add this folder", "Looking for movies…", path.isNotEmpty()) {
            val added = home.server.addLibrary(there, path, name, kind)
            home.say("${added.items} found in ${added.name}")
            onAdded()
            home.loadFilms()
            onClose()
        }
    }
}

@Composable
private fun ShareLibrary(home: Home, library: MediaLibrary, onClose: () -> Unit) = Paper("Share ${library.name}", onClose) {
    var people by remember { mutableStateOf<List<User>>(emptyList()) }
    var everyone by remember { mutableStateOf(false) }
    var chosen by remember { mutableStateOf<Set<Long>>(emptySet()) }
    var isKnown by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) {
        isKnown = home.trying {
            val now = home.server.librarySharing(library.id)
            people = home.server.people().filter { it.id != home.user.id }
            everyone = now.everyone
            chosen = now.people.toSet()
        }
    }
    Muted("People can watch what's in it. They can't see or change the device's other files.")
    Toggle("Everyone with an account", everyone) { everyone = it }
    if (!everyone) {
        for (one in people) Toggle(one.name, one.id in chosen) { chosen = if (it) chosen + one.id else chosen - one.id }
    }
    WorkButton(home, "Save", enabled = isKnown) {
        home.server.shareLibrary(library.id, Sharing(everyone, chosen.toList()))
        home.say("Saved")
        onClose()
    }
}
