package io.github.porchside.files

import android.Manifest
import android.net.Uri
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.grid.itemsIndexed
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import io.github.porchside.PorchsideApp
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.Route
import io.github.porchside.base.shape
import io.github.porchside.base.takesFiles
import io.github.porchside.core.Device
import io.github.porchside.core.Entry
import io.github.porchside.core.FileKind
import io.github.porchside.core.Listing
import io.github.porchside.core.fileKind
import io.github.porchside.core.formatSize
import io.github.porchside.core.joinPath
import io.github.porchside.core.nameOfPath
import io.github.porchside.core.titleMatches
import io.github.porchside.look.Action
import io.github.porchside.look.Confirm
import io.github.porchside.look.DeviceArt
import io.github.porchside.look.Field
import io.github.porchside.look.Menu
import io.github.porchside.look.MenuButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.Photo
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Problem
import io.github.porchside.look.Sign
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Tile
import io.github.porchside.look.Words
import io.github.porchside.look.WorkButton
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import io.github.porchside.pages.GridPage
import io.github.porchside.pages.wide
import io.github.porchside.settings.date
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private sealed interface Form {
    data object Folder : Form
    class Rename(val entry: Entry) : Form
    class Send(val entries: List<Entry>) : Form
    class Move(val entries: List<Entry>) : Form
    class Delete(val entries: List<Entry>) : Form
}

private fun count(entries: List<Entry>) = if (entries.size == 1) entries[0].name else "${entries.size} items"

/** One folder of a device. */
@Composable
fun FilesPage(home: Home, device: Long, path: String) {
    val context = LocalContext.current
    val settings = (context.applicationContext as PorchsideApp).door.settings
    var isList by remember { mutableStateOf(settings.getBoolean("files.list", false)) }
    var listing by remember { mutableStateOf(home.folders["$device $path"]) }
    var problem by remember { mutableStateOf("") }
    var words by rememberSaveable { mutableStateOf("") }
    var chosen by remember { mutableStateOf<Set<String>?>(null) }
    var form by remember { mutableStateOf<Form?>(null) }
    var fetching by remember { mutableStateOf<Fetching?>(null) }
    var round by remember { mutableIntStateOf(0) }

    val here = home.device(device)
    val name = here?.name ?: "This device"
    val title = if (path.isEmpty() || path == "/") name else nameOfPath(path)
    val folder = listing?.path ?: path
    val canWrite = listing?.writable == true
    val full = { entry: Entry -> joinPath(folder, entry.name) }

    suspend fun load() {
        try {
            listing = home.server.files(device, path).also { home.folders.put("$device $path", it) }
            problem = ""
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            listing = null
            problem = home.wordsFor(error)
        }
    }
    LaunchedEffect(device, path, round) { load() }
    val finish: () -> Unit = {
        form = null
        chosen = null
        round++
    }
    BackHandler(chosen != null) { chosen = null }

    // Sending something from here

    val askForNotes = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {}
    val send by rememberUpdatedState({ files: List<Uri> ->
        if (files.isNotEmpty() && here != null) {
            // So that people can see it while they use something else.
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) askForNotes.launch(Manifest.permission.POST_NOTIFICATIONS)
            home.transfers.send(files, here, folder)
            home.scope.launch {
                // Shows them once they have arrived.
                do delay(1_000) while (home.transfers.active.isNotEmpty())
                round++
            }
        }
    })
    val photos = rememberLauncherForActivityResult(ActivityResultContracts.PickMultipleVisualMedia()) { send(it) }
    val documents = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { send(it) }
    val tree = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { send(listOfNotNull(it)) }

    // Getting something from there

    /** More than one arrive as a ZIP file. */
    val fetch = { entries: List<Entry>, use: suspend Fetching.(String) -> Unit ->
        val single = entries.singleOrNull()?.takeIf { !it.folder }
        val address = if (single != null) home.server.downloadAddress(device, full(single), false) else home.server.archiveAddress(device, folder, entries.map { it.name })
        val now = Fetching(single?.name ?: "${entries.singleOrNull()?.name ?: title}.zip", single?.size?.toLong() ?: 0)
        fetching = now
        now.job = home.attempt { now.use(address) }.also { job -> job.invokeOnCompletion { if (fetching === now) fetching = null } }
    }

    val open = { entry: Entry ->
        val now = chosen
        val kind = fileKind(entry.name, entry.folder)
        when {
            now != null -> chosen = if (entry.name in now) now - entry.name else now + entry.name
            entry.folder -> home.open(Route.Files(device, full(entry)))
            isTv || kind in setOf(FileKind.IMAGE, FileKind.TEXT, FileKind.VIDEO, FileKind.AUDIO) ->
                home.open(Route.File(entry.name, home.server.downloadAddress(device, full(entry), true), kind))
            else -> fetch(listOf(entry)) { address -> open(context, home, address) }
        }
    }

    val actions = { entries: List<Entry> ->
        buildList {
            if (!isTv) {
                add(Action("Download", R.drawable.sign_download) {
                    fetch(entries) { address -> save(context, home, address) }
                    chosen = null
                })
            }
            add(Action("Send to a device", R.drawable.sign_send) { form = Form.Send(entries) })
            if (canWrite) {
                add(Action("Move", R.drawable.sign_folder_input) { form = Form.Move(entries) })
                if (entries.size == 1) add(Action("Rename", R.drawable.sign_pencil) { form = Form.Rename(entries[0]) })
                add(Action("Delete", R.drawable.sign_trash_2, danger = true) { form = Form.Delete(entries) })
            }
        }
    }

    Box(Modifier.fillMaxSize()) {
        GridPage(title, home::back, 118.dp, ::load, {
            if (chosen != null) {
                PlainButton("Done") { chosen = null }
            } else {
                if (canWrite) {
                    val newFolder = Action("New folder", R.drawable.sign_folder_plus) { form = Form.Folder }
                    if (isTv) {
                        SignButton(newFolder.sign, newFolder.name, onClick = newFolder.run)
                    } else {
                        MenuButton(
                            R.drawable.sign_plus, "Add",
                            listOf(
                                Action("Send photos", R.drawable.sign_image) { photos.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageAndVideo)) },
                                Action("Send files", R.drawable.sign_file) { documents.launch(arrayOf("*/*")) },
                                Action("Send a folder", R.drawable.sign_folder) { tree.launch(null) },
                                newFolder,
                            ),
                        )
                    }
                }
                val look = Action(if (isList) "Show as a grid" else "Show as a list", if (isList) R.drawable.sign_layout_grid else R.drawable.sign_list) {
                    isList = !isList
                    settings.edit { putBoolean("files.list", isList) }
                }
                MenuButton(
                    R.drawable.sign_ellipsis_vertical, "More",
                    listOf(
                        Action("Select", R.drawable.sign_circle_check) { chosen = emptySet() }, look,
                        Action("Transfers", R.drawable.sign_send) { home.transfers.isOpen = true },
                    ),
                )
            }
        }, isList) {
            val now = listing
            if (problem.isNotEmpty()) wide { Problem(problem) }
            if (now == null) {
                wide { if (problem.isEmpty()) Box(Modifier.padding(40.dp), Alignment.Center) { CircularProgressIndicator() } }
                return@GridPage
            }
            wide("above") { Above(home, device, name, now) }
            if (now.entries.size > 20) wide("find") { Field("Find in this folder", words, last = true) { words = it } }
            if (now.entries.isEmpty()) {
                val hint = if (!canWrite) "" else if (isTv) " Send something here from another device." else " Send files here with the button at the top."
                wide { Muted("This folder is empty.$hint", Modifier.padding(vertical = 30.dp)) }
            }
            // Names come from the device, so nothing makes sure that they are all different.
            itemsIndexed(now.entries.filter { words.isEmpty() || titleMatches(it.name, words) }, { place, it -> "$place ${it.name}" }) { _, entry ->
                var isOpen by remember { mutableStateOf(false) }
                Box {
                    val picture = if (fileKind(entry.name, entry.folder) == FileKind.IMAGE && entry.size < 6_000_000u) home.server.downloadAddress(device, full(entry), true) else null
                    FileTile(home, entry, isList, picture, chosen?.contains(entry.name), { isOpen = true }) { open(entry) }
                    Menu(actions(listOf(entry)), isOpen) { isOpen = false }
                }
            }
        }
        val picked = chosen?.let { all -> listing?.entries.orEmpty().filter { it.name in all } }
        if (picked != null) Picked(picked, actions(picked), Modifier.align(Alignment.BottomCenter))
    }

    fetching?.let { FetchingView(it) }
    when (val now = form) {
        null -> {}
        Form.Folder -> NameForm(home, "New folder", "Create folder", "", { form = null }) {
            home.server.newFolder(device, joinPath(folder, it))
            finish()
        }
        is Form.Rename -> NameForm(home, "Rename ${now.entry.name}", "Rename", now.entry.name, { form = null }) {
            home.server.moveFile(device, full(now.entry), joinPath(folder, it))
            finish()
        }
        is Form.Send -> PlaceForm(home, "Send ${count(now.entries)}", null, { form = null }) { other, to ->
            home.transfers.copy(device, now.entries.map(full), other, to)
            home.say("On its way to ${nameOfPath(to)}")
            finish()
        }
        is Form.Move -> PlaceForm(home, "Move ${count(now.entries)}", device, { form = null }) { _, to ->
            for (entry in now.entries) home.server.moveFile(device, full(entry), joinPath(to, entry.name))
            finish()
        }
        is Form.Delete -> Confirm(
            "Delete ${count(now.entries)}?",
            "This deletes ${if (now.entries.any { it.folder }) "everything inside as well, and " else ""}straight away. It doesn't go to the device's recycle bin.",
            "Delete", { form = null },
        ) {
            home.attempt {
                try {
                    for (entry in now.entries) home.server.deleteFile(device, full(entry))
                } finally {
                    finish()
                }
            }
        }
    }
}

/** The folders above this one. */
@Composable
private fun Above(home: Home, device: Long, name: String, listing: Listing) = Row(Modifier.horizontalScroll(rememberScrollState()), verticalAlignment = Alignment.CenterVertically) {
    if (listing.parent == null) return@Row
    val parts = listing.path.split("/").filter { it.isNotEmpty() }
    PlainButton("All of $name", sign = R.drawable.sign_hard_drive) { home.open(Route.Files(device, "/")) }
    parts.dropLast(1).forEachIndexed { place, part ->
        Sign(R.drawable.sign_chevron_right, size = 16.dp, tint = colours.muted)
        // On Windows, the first part is the letter of a drive.
        val above = parts.take(place + 1).joinToString("/")
        PlainButton(part) { home.open(Route.Files(device, if (listing.path.startsWith("/")) "/$above" else above)) }
    }
}

/** What to do with everything that is selected. */
@Composable
private fun Picked(entries: List<Entry>, actions: List<Action>, modifier: Modifier) = Row(
    modifier.padding(12.dp).fillMaxWidth().shadow(12.dp, Space.card).background(colours.raised, Space.card).padding(start = 18.dp, end = 6.dp, top = 4.dp, bottom = 4.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    Text(if (entries.isEmpty()) "Choose something" else "${entries.size} selected", Modifier.weight(1f).padding(vertical = 12.dp), style = Words.card)
    if (entries.isNotEmpty()) for (action in actions) SignButton(action.sign, action.name, if (action.danger) colours.danger else colours.leaf, action.run)
}

/** How a file or folder looks. */
@Composable
private fun FileTile(home: Home, entry: Entry, isList: Boolean, picture: String?, isChosen: Boolean?, onHold: () -> Unit, onClick: () -> Unit) {
    val date = remember(entry) { date(entry.modified) }
    Tile(
        onClick, Modifier.fillMaxWidth().alpha(if (entry.name.startsWith(".")) 0.6f else 1f).testTag("file ${entry.name}"), onHold,
        chosen = isChosen == true, plain = true, shape = Space.small, spot = entry.name,
    ) {
        if (isList) {
            Row(Modifier.fillMaxWidth().padding(8.dp), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
                FilePicture(home, entry, picture, 44.dp, Modifier.size(44.dp))
                Column(Modifier.weight(1f)) {
                    Text(entry.name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Muted(if (entry.folder) date else "${formatSize(entry.size)}, $date", small = true)
                }
                if (isChosen != null) Mark(isChosen)
            }
        } else {
            Column(Modifier.padding(6.dp)) {
                Box {
                    FilePicture(home, entry, picture, 160.dp, Modifier.fillMaxWidth().aspectRatio(4f / 3f))
                    if (isChosen != null) Mark(isChosen, Modifier.align(Alignment.TopEnd).padding(6.dp))
                }
                Text(entry.name, Modifier.padding(top = 5.dp), style = Words.file, maxLines = 2, overflow = TextOverflow.Ellipsis)
                if (!entry.folder) Muted(formatSize(entry.size), small = true)
            }
        }
    }
}

@Composable
private fun Mark(isChosen: Boolean, modifier: Modifier = Modifier) = Box(modifier.size(26.dp).background(colours.raised, CircleShape), Alignment.Center) {
    if (isChosen) Sign(R.drawable.sign_circle_check, size = 24.dp, tint = colours.leaf)
}

@Composable
private fun FilePicture(home: Home, entry: Entry, picture: String?, size: Dp, modifier: Modifier) = Box(modifier.clip(Space.small).background(colours.backdrop), Alignment.Center) {
    val kind = fileKind(entry.name, entry.folder)
    val sign = @Composable {
        val colour = when (kind) {
            FileKind.FOLDER -> colours.leaf
            FileKind.IMAGE, FileKind.VIDEO, FileKind.AUDIO -> colours.lamp
            else -> colours.muted
        }
        Sign(kind.sign, size = if (size > 60.dp) 40.dp else 24.dp, tint = colour)
    }
    if (picture == null) sign() else Photo(home, picture, size, Modifier.fillMaxSize()) { sign() }
}

@get:DrawableRes
private val FileKind.sign
    get() = when (this) {
        FileKind.FOLDER -> R.drawable.sign_folder
        FileKind.IMAGE -> R.drawable.sign_image
        FileKind.VIDEO -> R.drawable.sign_film
        FileKind.AUDIO -> R.drawable.sign_music
        FileKind.TEXT -> R.drawable.sign_file_text
        FileKind.ARCHIVE -> R.drawable.sign_file_archive
        FileKind.OTHER -> R.drawable.sign_file
    }

/** For a new folder, and for a new name. */
@Composable
private fun NameForm(home: Home, title: String, action: String, first: String, onClose: () -> Unit, work: suspend (String) -> Unit) = Paper(title, onClose) {
    var name by remember { mutableStateOf(first) }
    Field("Name", name, tag = "file name", first = true, last = true) { name = it }
    WorkButton(home, action, enabled = name.isNotEmpty() && "/" !in name) { work(name) }
}

/** Chooses a device, unless it is known, and a folder there. */
@Composable
private fun PlaceForm(home: Home, title: String, device: Long?, onClose: () -> Unit, work: suspend (Long, String) -> Unit) = Paper(title, onClose) {
    var to by remember { mutableStateOf(device) }
    var folder by remember { mutableStateOf("") }
    if (device == null) {
        DeviceChoice(home.devices.orEmpty().filter { it.takesFiles }, to, "to") {
            to = it
            folder = ""
        }
    }
    to?.let { there ->
        FolderPicker(home, there, folder) { folder = it }
        WorkButton(home, if (folder.isEmpty()) "Choose a folder" else "To ${nameOfPath(folder)}", enabled = folder.isNotEmpty()) { work(there, folder) }
    }
}

/** One of the devices that are on. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DeviceChoice(devices: List<Device>, chosen: Long?, tag: String, onChoose: (Long) -> Unit) = FlowRow(
    horizontalArrangement = Arrangement.spacedBy(10.dp), verticalArrangement = Arrangement.spacedBy(10.dp),
) {
    for (one in devices) {
        Tile({ onChoose(one.id) }, Modifier.width(132.dp).testTag("$tag ${one.name}"), enabled = one.online, chosen = one.id == chosen) {
            Column(Modifier.fillMaxWidth().padding(10.dp), horizontalAlignment = Alignment.CenterHorizontally) {
                DeviceArt(one.shape, on = one.online)
                Text(one.name, style = Words.card, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
        }
    }
}

/** Goes through the folders of a device. The path is always the open one. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun FolderPicker(home: Home, device: Long, path: String, onChange: (String) -> Unit) {
    var goal by remember(device) { mutableStateOf("") }
    var listing by remember(device) { mutableStateOf<Listing?>(null) }
    var problem by remember(device) { mutableStateOf("") }
    LaunchedEffect(device, goal) {
        try {
            val found = home.server.files(device, goal)
            listing = found
            problem = ""
            onChange(found.path)
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            problem = home.wordsFor(error)
        }
    }
    Text(path.ifEmpty { "Opening…" }, color = colours.muted, style = Words.code)
    Problem(problem)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        listing?.parent?.let { above -> FolderTile("Up one folder", R.drawable.sign_corner_left_up) { goal = above } }
        for (entry in listing?.entries.orEmpty()) {
            if (entry.folder && !entry.name.startsWith(".")) FolderTile(entry.name, R.drawable.sign_folder) { goal = joinPath(listing!!.path, entry.name) }
        }
    }
}

@Composable
private fun FolderTile(name: String, @DrawableRes sign: Int, onClick: () -> Unit) = Tile(onClick, Modifier.width(170.dp).testTag("folder $name"), shape = Space.small) {
    Row(Modifier.padding(13.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
        Sign(sign, size = 20.dp, tint = colours.leaf)
        Text(name, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}
