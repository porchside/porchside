package io.github.porchside.files

import android.view.SurfaceView
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.gestures.TransformableState
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.gestures.transformable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.isSpecified
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import io.github.porchside.R
import io.github.porchside.base.Connection
import io.github.porchside.base.Home
import io.github.porchside.base.await
import io.github.porchside.core.FileKind
import io.github.porchside.core.formatClock
import io.github.porchside.films.FillScreen
import io.github.porchside.films.load
import io.github.porchside.films.newPlayer
import io.github.porchside.look.Dark
import io.github.porchside.look.MomentSlider
import io.github.porchside.look.Photo
import io.github.porchside.look.SignButton
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import java.io.IOException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A file to look at without getting all of it first. */
@Composable
fun Viewer(home: Home, name: String, address: String, kind: FileKind) = when (kind) {
    FileKind.TEXT -> Column(Modifier.fillMaxSize().background(colours.ground).safeDrawingPadding()) {
        Bar(home, name)
        Words(home, address)
    }
    else -> Dark {
        Column(Modifier.fillMaxSize().background(Color.Black).safeDrawingPadding()) {
            Bar(home, name)
            Box(Modifier.weight(1f).fillMaxWidth(), Alignment.Center) {
                when (kind) {
                    FileKind.IMAGE -> Picture(home, address)
                    FileKind.VIDEO, FileKind.AUDIO -> Sounding(home, address)
                    else -> Text("This kind of file can't be shown here.")
                }
            }
        }
    }
}

@Composable
private fun Bar(home: Home, name: String) = Row(Modifier.fillMaxWidth().padding(4.dp), verticalAlignment = Alignment.CenterVertically) {
    if (!isTv) SignButton(R.drawable.sign_arrow_left, "Close", onClick = home::back)
    Text(name, Modifier.padding(8.dp), colours.ink, style = Words.card, maxLines = 1, overflow = TextOverflow.Ellipsis)
}

@Composable
private fun Picture(home: Home, address: String) {
    var size by remember { mutableFloatStateOf(1f) }
    var place by remember { mutableStateOf(Offset.Zero) }
    var middle by remember { mutableStateOf(Offset.Zero) }
    val fingers = remember {
        TransformableState { at, zoom, moved, _ ->
            val next = (size * zoom).coerceIn(1f, 6f)
            // What is between the fingers stays there, and the picture can't get lost.
            val from = if (at.isSpecified) at - middle else Offset.Zero
            val to = from - (from - place) * (next / size) + moved
            val most = middle * (next - 1)
            place = Offset(to.x.coerceIn(-most.x, most.x), to.y.coerceIn(-most.y, most.y))
            size = next
        }
    }
    Photo(
        home, address, 1080.dp,
        Modifier.fillMaxSize().onSizeChanged { middle = Offset(it.width / 2f, it.height / 2f) }.transformable(fingers).graphicsLayer {
            scaleX = size
            scaleY = size
            translationX = place.x
            translationY = place.y
        }.testTag("picture"),
        ContentScale.Fit,
    ) { isMissing -> if (isMissing) Text("This picture can't be shown here.", color = Color.White) else CircularProgressIndicator(color = Color.White) }
}

@Composable
private fun Words(home: Home, address: String) {
    var text by remember { mutableStateOf("Opening…") }
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    val focus = remember { FocusRequester() }
    LaunchedEffect(address) {
        text = try {
            val request = Connection.ask(address, home.server.headers()).header("Range", "bytes=0-199999").build()
            val body = Connection.client.newCall(request).await().use { answer ->
                // There is no beginning of an empty file.
                if (answer.code == 416) return@use ByteArray(0)
                if (!answer.isSuccessful) throw IOException()
                withContext(Dispatchers.IO) { answer.body.bytes() }
            }
            String(body).ifEmpty { "This file is empty." }
        } catch (_: IOException) {
            "This file couldn't be opened."
        }
        if (isTv) focus.requestFocus()
    }
    val page = Modifier.fillMaxSize().verticalScroll(scroll).padding(20.dp).testTag("text")
    if (isTv) {
        val move: (Float) -> Unit = { by -> scope.launch { scroll.scrollBy(by) } }
        Text(
            text,
            Modifier.focusRequester(focus).onKeyEvent { event ->
                if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
                when (event.key) {
                    Key.DirectionDown -> move(300f)
                    Key.DirectionUp -> move(-300f)
                    else -> return@onKeyEvent false
                }
                true
            }.focusable().then(page),
            style = Words.code,
        )
    } else {
        SelectionContainer { Text(text, page, style = Words.code) }
    }
}

/** Plays something that isn't in the library. */
@Composable
private fun Sounding(home: Home, address: String) {
    val context = LocalContext.current
    val player = remember { newPlayer(context) }
    var shape by remember { mutableFloatStateOf(0f) }
    var isPlaying by remember { mutableStateOf(true) }
    var isBroken by remember { mutableStateOf(false) }
    var time by remember { mutableLongStateOf(0) }
    var length by remember { mutableLongStateOf(0) }
    val focus = remember { FocusRequester() }
    val skip = { by: Long -> player.seekTo((player.currentPosition + by).coerceIn(0, maxOf(0, length))) }
    val toggle = { if (player.playWhenReady) player.pause() else player.play() }
    FillScreen(hideBars = false)
    DisposableEffect(address) {
        player.addListener(object : Player.Listener {
            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.height > 0) shape = videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height
            }

            override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
                isPlaying = playWhenReady
            }

            override fun onPlayerError(error: PlaybackException) {
                isBroken = true
            }
        })
        player.load(address, home.server)
        player.playWhenReady = true
        onDispose { player.release() }
    }
    LaunchedEffect(player) {
        if (isTv) focus.requestFocus()
        while (true) {
            time = player.currentPosition
            length = maxOf(0, player.duration)
            delay(250)
        }
    }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { player.pause() }
    Column(
        Modifier.fillMaxSize().focusRequester(focus).onKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onKeyEvent false
            when (event.key) {
                Key.DirectionLeft, Key.MediaRewind -> skip(-10_000)
                Key.DirectionRight, Key.MediaFastForward -> skip(10_000)
                Key.DirectionCenter, Key.Enter, Key.MediaPlayPause, Key.MediaPlay, Key.MediaPause, Key.Spacebar -> toggle()
                else -> return@onKeyEvent false
            }
            true
        }.focusable(isTv),
        Arrangement.Center, Alignment.CenterHorizontally,
    ) {
        Spacer(Modifier.weight(1f))
        if (isBroken) Text("This file can't be played here.", color = Color.White)
        val frame = if (shape > 0) Modifier.aspectRatio(shape) else Modifier.aspectRatio(16f / 9f)
        if (!isBroken) AndroidView({ SurfaceView(it).also(player::setVideoSurfaceView) }, frame.clickable(onClick = toggle))
        Spacer(Modifier.weight(1f))
        Row(Modifier.fillMaxWidth().padding(16.dp, 8.dp), Arrangement.spacedBy(10.dp), Alignment.CenterVertically) {
            if (!isTv) SignButton(if (isPlaying) R.drawable.sign_pause else R.drawable.sign_play, if (isPlaying) "Pause" else "Play", Color.White, toggle)
            Text(formatClock(time / 1000.0), color = Color.White, style = Words.small)
            MomentSlider(if (length > 0) time.toFloat() / length else 0f, Modifier.weight(1f), enabled = !isTv && length > 0) { player.seekTo((it * length).toLong()) }
            Text(formatClock(length / 1000.0), color = Color.White, style = Words.small)
        }
    }
}
