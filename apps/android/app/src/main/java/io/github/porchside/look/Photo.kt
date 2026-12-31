package io.github.porchside.look

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.foundation.Image
import androidx.compose.foundation.layout.Box
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.unit.Dp
import androidx.exifinterface.media.ExifInterface
import io.github.porchside.base.Connection
import io.github.porchside.base.Home
import io.github.porchside.base.await
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

/** A picture from the server, or something else until it is there. That gets to know if it never will be. */
@Composable
fun Photo(home: Home, address: String, size: Dp, modifier: Modifier = Modifier, scale: ContentScale = ContentScale.Crop, other: @Composable (isMissing: Boolean) -> Unit) {
    val pixels = with(LocalDensity.current) { size.roundToPx() }
    var picture by remember(address) { mutableStateOf(Pictures.known(address, pixels)) }
    var isMissing by remember(address) { mutableStateOf(false) }
    LaunchedEffect(address) {
        if (picture == null) picture = Pictures.load(home, address, pixels)
        isMissing = picture == null
    }
    Box(modifier, Alignment.Center) {
        picture?.let { Image(it.asImageBitmap(), null, Modifier.matchParentSize(), contentScale = scale) } ?: other(isMissing)
    }
}

object Pictures {
    private const val MOST_BYTES = 80_000_000L
    private const val MOST_PIXELS = 12_000_000L

    private val cache = object : LruCache<String, Bitmap>((Runtime.getRuntime().maxMemory() / 6).toInt()) {
        override fun sizeOf(key: String, value: Bitmap) = value.allocationByteCount
    }

    fun known(address: String, pixels: Int): Bitmap? = cache.get("$pixels $address")

    suspend fun load(home: Home, address: String, pixels: Int): Bitmap? = withContext(Dispatchers.IO) {
        try {
            val answer = Connection.client.newCall(Connection.ask(address, home.server.headers()).build()).await()
            val bytes = answer.use { if (it.code == 200 && it.body.contentLength() < MOST_BYTES) it.body.bytes() else null }
            bytes?.let { shrink(it, pixels) }?.also { cache.put("$pixels $address", it) }
        } catch (_: IOException) {
            null
        }
    }

    fun forget() = cache.evictAll()

    /** Photos have many more pixels than fit on a small tile. */
    private fun shrink(bytes: ByteArray, pixels: Int): Bitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        var step = 1
        while (minOf(size.outWidth, size.outHeight) / (step * 2) >= pixels) step *= 2
        // Android can't draw more at once, such as a very wide one.
        while (size.outWidth.toLong() / step * (size.outHeight / step) > MOST_PIXELS) step *= 2
        val picture = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, BitmapFactory.Options().apply { inSampleSize = step }) ?: return null
        val turn = ExifInterface(bytes.inputStream()).rotationDegrees
        if (turn == 0) return picture
        val turned = android.graphics.Matrix().apply { postRotate(turn.toFloat()) }
        return Bitmap.createBitmap(picture, 0, 0, picture.width, picture.height, turned, true)
    }
}
