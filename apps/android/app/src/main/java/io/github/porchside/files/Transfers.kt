package io.github.porchside.files

import android.app.Application
import android.content.ContentResolver
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.porchside.R
import io.github.porchside.base.Connection
import io.github.porchside.base.Home
import io.github.porchside.base.await
import io.github.porchside.core.CopyStage
import io.github.porchside.core.Copying
import io.github.porchside.core.Device
import io.github.porchside.core.Problem
import io.github.porchside.core.formatSize
import io.github.porchside.core.joinPath
import io.github.porchside.look.Card
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import java.io.FileNotFoundException
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineStart
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import okhttp3.MediaType
import okhttp3.RequestBody
import okio.BufferedSink

/** Everything that is on its way, from here or between devices. */
class Transfers(private val app: Application, private val home: Home) {
    class Item(val name: String, val way: String, total: Long, val copy: Long? = null) {
        var total by mutableLongStateOf(total)
        var sent by mutableLongStateOf(0)
        var stage by mutableStateOf(CopyStage.RUNNING)

        /** What went wrong, or something to know. */
        var words by mutableStateOf("")
        var job: Job? = null
    }

    private val uploads = mutableStateListOf<Item>()
    private var copies by mutableStateOf<List<Copying>>(emptyList())
    var isOpen by mutableStateOf(false)

    private val oneByOne = Mutex()
    private var watching: Job? = null

    val all: List<Item>
        get() = uploads + copies.map { copy ->
            Item(copy.name, "${copy.from} → ${copy.to}", copy.total.toLong(), copy.id).apply {
                sent = copy.copied.toLong()
                stage = copy.stage
                words = copy.error ?: ""
            }
        }

    val active get() = all.filter { it.stage == CopyStage.RUNNING }

    // Between devices

    suspend fun copy(from: Long, paths: List<String>, to: Long, folder: String) {
        home.server.copy(from, paths, to, folder)
        watch()
    }

    /** Follows copies until all of them have ended. */
    fun watch() {
        if (watching?.isActive == true) return
        watching = home.scope.launch {
            while (true) {
                val now = try {
                    home.server.copies()
                } catch (_: Problem) {
                    // The connection may come back.
                    delay(4_000)
                    continue
                }
                val going = copies.filter { it.stage == CopyStage.RUNNING }.map { it.id }
                now.find { it.stage == CopyStage.FAILED && it.id in going }?.let { home.say("${it.name}: ${it.error ?: "It couldn't be copied."}", bad = true) }
                copies = now
                if (now.none { it.stage == CopyStage.RUNNING }) break
                delay(800)
            }
        }
    }

    fun cancel(item: Item) {
        if (item.copy != null) {
            home.attempt { home.server.cancelCopy(item.copy) }
        } else {
            item.stage = CopyStage.CANCELLED
            item.job?.cancel()
        }
    }

    // From here

    /** Sends files or whole folders, one after the other. */
    fun send(files: List<Uri>, to: Device, folder: String) {
        for (file in files) {
            val job = home.scope.launch(start = CoroutineStart.LAZY) {
                val found = withContext(Dispatchers.IO) { runCatching { look(file) }.getOrNull() }
                if (found == null) {
                    home.say("Some of them couldn't be read.", bad = true)
                    return@launch
                }
                val item = Item(found.name, "This ${Build.MODEL} → ${to.name}", found.parts.sumOf { maxOf(0, it.size) })
                item.job = coroutineContext[Job]
                uploads.add(0, item)
                Porter.begin(app)
                try {
                    oneByOne.withLock { send(found, item, to, folder) }
                } finally {
                    Porter.end()
                }
            }
            job.start()
        }
    }

    private suspend fun send(found: Found, item: Item, to: Device, folder: String) {
        val path = joinPath(folder, found.name)
        var alreadyThere = 0
        try {
            if (found.isFolder) makeFolder(to, path)
            for (part in found.parts) {
                val place = if (part.path.isEmpty()) path else joinPath(path, part.path)
                if (part.uri == null) makeFolder(to, place) else if (!put(part, to, place, item)) alreadyThere++
            }
            if (alreadyThere > 0 && !found.isFolder) throw Problem.Refused(409u, "Something with this name is already there.")
            if (alreadyThere > 0) item.words = "Done, $alreadyThere ${if (alreadyThere == 1) "file was" else "files were"} already there"
            item.total = maxOf(item.total, item.sent)
            item.sent = item.total
            item.stage = CopyStage.DONE
        } catch (error: Exception) {
            if (error is CancellationException) {
                item.stage = CopyStage.CANCELLED
                throw error
            }
            item.words = home.wordsFor(error)
            item.stage = CopyStage.FAILED
            home.say("${item.name}: ${item.words}", bad = true)
        }
    }

    private suspend fun makeFolder(on: Device, path: String) {
        try {
            home.server.newFolder(on.id, path)
        } catch (error: Problem.Refused) {
            // What is missing in a folder that is already there gets added to it.
            if (error.status != 409.toUShort()) throw error
        }
    }

    /** Says whether there wasn't something with this name already. */
    private suspend fun put(part: Part, on: Device, path: String, item: Item): Boolean {
        val before = item.sent
        val address = home.server.uploadAddress(on.id, path, false)
        val request = Connection.ask(address, home.server.headers()).put(Body(app.contentResolver, part) { item.sent = before + it }).build()
        try {
            Connection.client.newCall(request).await().use { answer ->
                if (answer.code == 409) return false
                val body = withContext(Dispatchers.IO) { answer.body.bytes() }
                home.server.check(answer.code.toUShort(), body)
                return true
            }
        } catch (_: FileNotFoundException) {
            throw Problem.Refused(400u, "This file couldn't be read.")
        } catch (_: IOException) {
            throw Problem.Unreachable("The connection was lost.")
        }
    }

    /** A file on its way, a piece at a time. */
    private class Body(private val files: ContentResolver, private val part: Part, private val onSent: (Long) -> Unit) : RequestBody() {
        override fun contentType(): MediaType? = null

        override fun contentLength() = part.size

        // Reading it a second time could give something else.
        override fun isOneShot() = true

        override fun writeTo(sink: BufferedSink) = try {
            val source = files.openInputStream(part.uri!!) ?: throw FileNotFoundException()
            source.use {
                val piece = ByteArray(64 * 1024)
                var sent = 0L
                while (true) {
                    val count = it.read(piece)
                    if (count < 0) break
                    sink.write(piece, 0, count)
                    sent += count
                    onSent(sent)
                }
            }
        } catch (_: RuntimeException) {
            // It belongs to another app, which may not allow this any more.
            throw FileNotFoundException()
        }
    }

    // What someone chose

    /** A file, or a folder if there is nothing to read. */
    private class Part(val path: String, val uri: Uri?, val size: Long)

    private class Found(val name: String, val isFolder: Boolean, val parts: List<Part>)

    private fun look(at: Uri): Found? {
        if (!DocumentsContract.isTreeUri(at)) {
            app.contentResolver.query(at, arrayOf(OpenableColumns.DISPLAY_NAME, OpenableColumns.SIZE), null, null, null)?.use { row ->
                if (!row.moveToFirst()) return null
                val name = row.getString(0) ?: return null
                return Found(safe(name), false, listOf(Part("", at, if (row.isNull(1)) -1 else row.getLong(1))))
            }
            return null
        }
        val top = DocumentsContract.getTreeDocumentId(at)
        val columns = arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME)
        val name = app.contentResolver.query(DocumentsContract.buildDocumentUriUsingTree(at, top), columns, null, null, null)
            ?.use { row -> if (row.moveToFirst()) row.getString(0) else null } ?: return null
        val parts = mutableListOf<Part>()
        collect(at, top, "", parts)
        return Found(safe(name), true, parts)
    }

    /** Everything in a folder, folders before what is in them. */
    private fun collect(tree: Uri, folder: String, path: String, into: MutableList<Part>) {
        val columns = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID, DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE, DocumentsContract.Document.COLUMN_SIZE,
        )
        app.contentResolver.query(DocumentsContract.buildChildDocumentsUriUsingTree(tree, folder), columns, null, null, null)?.use { row ->
            while (row.moveToNext()) {
                val id = row.getString(0)
                val name = safe(row.getString(1) ?: continue)
                val place = if (path.isEmpty()) name else "$path/$name"
                if (row.getString(2) == DocumentsContract.Document.MIME_TYPE_DIR) {
                    into += Part(place, null, 0)
                    collect(tree, id, place, into)
                } else {
                    into += Part(place, DocumentsContract.buildDocumentUriUsingTree(tree, id), if (row.isNull(3)) -1 else row.getLong(3))
                }
            }
        }
    }

    /** Other apps choose these names, and they mustn't lead somewhere else. */
    private fun safe(name: String) = name.replace('/', '_').let { if (it == "." || it == "..") "_" else it }
}

/** Shows that something is on its way, wherever someone is in the app. */
@Composable
fun TransferPill(home: Home, modifier: Modifier = Modifier) {
    val transfers = home.transfers
    LaunchedEffect(home) { transfers.watch() }
    val active = transfers.active
    if (active.isNotEmpty()) {
        Row(
            modifier.shadow(12.dp, Space.card).clip(Space.card).background(colours.raised).clickable { transfers.isOpen = true }
                .padding(18.dp, 14.dp).testTag("sending"),
            Arrangement.spacedBy(14.dp), Alignment.CenterVertically,
        ) {
            Text("Sending ${active.size}", style = Words.card)
            val total = active.sumOf { it.total }
            LinearProgressIndicator({ if (total == 0L) 0f else (active.sumOf { it.sent }.toFloat() / total).coerceIn(0f, 1f) }, Modifier.width(90.dp))
        }
    }
    if (transfers.isOpen) TransferList(transfers) { transfers.isOpen = false }
}

@Composable
private fun TransferList(transfers: Transfers, onClose: () -> Unit) = Paper("Transfers", onClose) {
    val all = transfers.all
    for (item in all) {
        Card {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Column(Modifier.weight(1f), Arrangement.spacedBy(4.dp)) {
                    Text(item.name, style = Words.card, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    Muted(item.way, small = true)
                    if (item.stage == CopyStage.RUNNING) {
                        LinearProgressIndicator({ (item.sent.toFloat() / maxOf(1, item.total)).coerceIn(0f, 1f) }, Modifier.fillMaxWidth())
                        Muted("${formatSize(item.sent.toULong())} of ${formatSize(item.total.toULong())}", small = true)
                    } else {
                        val words = when (item.stage) {
                            CopyStage.FAILED -> "Failed"
                            CopyStage.CANCELLED -> "Cancelled"
                            else -> "Done"
                        }
                        Text(item.words.ifEmpty { words }, color = if (item.stage == CopyStage.FAILED) colours.danger else colours.ink, style = Words.small)
                    }
                }
                if (item.stage == CopyStage.RUNNING) SignButton(R.drawable.sign_x, "Cancel ${item.name}") { transfers.cancel(item) }
            }
        }
    }
    if (all.isEmpty()) Muted("Nothing has been sent yet.")
}
