package io.github.porchside.files

import android.content.ActivityNotFoundException
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import android.webkit.MimeTypeMap
import androidx.annotation.RequiresApi
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.core.content.FileProvider
import io.github.porchside.base.Connection
import io.github.porchside.base.Home
import io.github.porchside.base.await
import io.github.porchside.core.Problem
import io.github.porchside.core.formatSize
import io.github.porchside.look.Muted
import io.github.porchside.look.PlainButton
import io.github.porchside.look.colours
import java.io.File
import java.io.IOException
import java.io.OutputStream
import java.util.UUID
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.awaitCancellation
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A file on its way to this phone. */
class Fetching(val name: String, val total: Long) {
    var got by mutableLongStateOf(0)
        private set
    var job: Job? = null

    private val type get() = MimeTypeMap.getSingleton().getMimeTypeFromExtension(name.substringAfterLast('.', "").lowercase()) ?: "application/octet-stream"

    /** Puts it where someone finds it later. */
    suspend fun save(context: Context, home: Home, address: String) {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            saveToDownloads(context, home, address)
            home.say("$name is in your downloads")
        } else {
            // There, only the person can choose a place outside the app.
            val send = Intent(Intent.ACTION_SEND).setType(type).putExtra(Intent.EXTRA_STREAM, share(context, keep(context, home, address)))
            context.startActivity(Intent.createChooser(send.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null))
        }
    }

    /** Shows it in an app that can. */
    suspend fun open(context: Context, home: Home, address: String) {
        val file = share(context, keep(context, home, address))
        try {
            context.startActivity(Intent(Intent.ACTION_VIEW).setDataAndType(file, type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION))
        } catch (_: ActivityNotFoundException) {
            home.say("No app here can open this file. You can still download it.", bad = true)
        }
    }

    private fun share(context: Context, file: File) = FileProvider.getUriForFile(context, "${context.packageName}.files", file)

    private suspend fun keep(context: Context, home: Home, address: String): File = withContext(Dispatchers.IO) {
        val folder = File(shelf(context), UUID.randomUUID().toString()).apply { mkdirs() }
        // The name comes from another computer.
        val file = File(folder, name.replace('/', '_').ifEmpty { "file" })
        try {
            file.outputStream().use { get(home, address, it) }
        } catch (error: Exception) {
            folder.deleteRecursively()
            throw error
        }
        file
    }

    @RequiresApi(Build.VERSION_CODES.Q)
    private suspend fun saveToDownloads(context: Context, home: Home, address: String) = withContext(Dispatchers.IO) {
        val files = context.contentResolver
        val about = ContentValues().apply {
            put(MediaStore.MediaColumns.DISPLAY_NAME, name)
            put(MediaStore.MediaColumns.MIME_TYPE, type)
            put(MediaStore.MediaColumns.RELATIVE_PATH, Environment.DIRECTORY_DOWNLOADS)
            put(MediaStore.MediaColumns.IS_PENDING, 1)
        }
        val place = files.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, about) ?: throw Problem.Refused(400u, "There's no room for this file.")
        try {
            files.openOutputStream(place)!!.use { get(home, address, it) }
            files.update(place, ContentValues().apply { put(MediaStore.MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (error: Exception) {
            files.delete(place, null, null)
            throw error
        }
    }

    private suspend fun get(home: Home, address: String, into: OutputStream) = withContext(Dispatchers.IO) {
        Porter.begin(home.app)
        val call = Connection.client.newCall(Connection.ask(address, home.server.headers()).build())
        // Someone can cancel it even while nothing arrives.
        val guard = launch {
            try {
                awaitCancellation()
            } finally {
                call.cancel()
            }
        }
        try {
            call.await().use { answer ->
                if (answer.code != 200) home.server.check(answer.code.toUShort(), answer.body.bytes())
                val source = answer.body.byteStream()
                val piece = ByteArray(64 * 1024)
                while (true) {
                    ensureActive()
                    val count = source.read(piece)
                    if (count < 0) break
                    try {
                        into.write(piece, 0, count)
                    } catch (_: IOException) {
                        throw Problem.Refused(400u, "This file couldn't be saved here. Is there enough room?")
                    }
                    got += count
                }
            }
        } catch (_: IOException) {
            ensureActive()
            throw Problem.Unreachable("The connection was lost.")
        } finally {
            guard.cancel()
            Porter.end()
        }
    }

    companion object {
        private fun shelf(context: Context) = File(context.cacheDir, "fetched")

        /** Other apps have long read what was opened in them last time. */
        fun tidy(context: Context) {
            shelf(context).deleteRecursively()
        }
    }
}

@Composable
fun FetchingView(fetching: Fetching) = AlertDialog(
    {},
    confirmButton = { PlainButton("Cancel") { fetching.job?.cancel() } },
    title = { Text(fetching.name, maxLines = 2, overflow = TextOverflow.Ellipsis) },
    text = {
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (fetching.total > 0) {
                LinearProgressIndicator({ (fetching.got.toFloat() / fetching.total).coerceIn(0f, 1f) }, Modifier.fillMaxWidth())
                Muted("${formatSize(fetching.got.toULong())} of ${formatSize(fetching.total.toULong())}", small = true)
            } else {
                LinearProgressIndicator(Modifier.fillMaxWidth())
                Muted(formatSize(fetching.got.toULong()), small = true)
            }
        }
    },
    containerColor = colours.raised,
)
