package io.github.porchside.films

import android.view.SurfaceView
import android.view.WindowManager
import android.view.accessibility.AccessibilityManager
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.annotation.DrawableRes
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.focusable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.max
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.getSystemService
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import io.github.porchside.PorchsideApp
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.quietly
import io.github.porchside.core.formatClock
import io.github.porchside.core.mediaLabel
import io.github.porchside.look.Heading
import io.github.porchside.look.MainButton
import io.github.porchside.look.MomentSlider
import io.github.porchside.look.Paper
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Sign
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Tile
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import kotlin.math.abs
import kotlinx.coroutines.delay

/** Uses the whole screen, and keeps it on. */
@Composable
fun FillScreen(hideBars: Boolean = true) {
    val window = LocalActivity.current!!.window
    DisposableEffect(hideBars) {
        val bars = WindowCompat.getInsetsController(window, window.decorView)
        bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        if (hideBars) bars.hide(WindowInsetsCompat.Type.systemBars())
        onDispose { bars.show(WindowInsetsCompat.Type.systemBars()) }
    }
    DisposableEffect(Unit) {
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
        onDispose { window.clearFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON) }
    }
}

@Composable
fun PlayerPage(home: Home, id: Long) {
    val context = LocalContext.current
    val playing = remember { Playing(context, home, (context.applicationContext as PorchsideApp).door.settings) }
    var isShown by remember { mutableStateOf(true) }
    var isChoosing by remember { mutableStateOf(false) }
    /** Counts what someone does, because the buttons go away some time after it. */
    var touched by remember { mutableIntStateOf(0) }
    val wake: () -> Unit = {
        isShown = true
        touched++
    }
    val act: (() -> Unit) -> Unit = { work ->
        work()
        touched++
    }
    val film = remember { FocusRequester() }
    val pause = remember { FocusRequester() }
    var shape by remember { mutableFloatStateOf(16f / 9f) }

    FillScreen()
    LaunchedEffect(Unit) { playing.open(id) }
    DisposableEffect(Unit) { onDispose { playing.close() } }
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { playing.pause() }
    LaunchedEffect(touched, playing.isPaused, playing.isWaiting, isChoosing) {
        delay(4_000)
        // TalkBack can only read what is there.
        if (context.getSystemService<AccessibilityManager>()?.isTouchExplorationEnabled == true) return@LaunchedEffect
        if (!playing.isPaused && !playing.isWaiting && !isChoosing) isShown = false
    }
    LaunchedEffect(playing.isPaused) { wake() }
    LaunchedEffect(playing.isOver) { if (playing.isOver) home.back() }
    LaunchedEffect(isShown) { quietly { (if (isShown) pause else film).requestFocus() } }
    BackHandler(isShown && isTv && !playing.isPaused && !playing.isWaiting) { isShown = false }

    BoxWithConstraints(
        Modifier.fillMaxSize().background(Color.Black).onPreviewKeyEvent { event ->
            if (event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
            // Going from one button to the next keeps them there.
            touched++
            when (event.key) {
                Key.MediaPlayPause, Key.MediaPlay, Key.MediaPause, Key.Spacebar -> act { playing.toggle() }
                Key.MediaFastForward -> act { playing.skip(30.0) }
                Key.MediaRewind -> act { playing.skip(-10.0) }
                Key.MediaNext -> act { playing.playNext() }
                else -> return@onPreviewKeyEvent false
            }
            true
        },
        Alignment.Center,
    ) {
        Picture(playing, shape) { shape = it }
        // What fingers and the remote do while nothing but the film is seen.
        Box(
            Modifier.fillMaxSize().focusRequester(film)
                .onPreviewKeyEvent { event ->
                    if (isShown || event.type != KeyEventType.KeyDown) return@onPreviewKeyEvent false
                    when (event.key) {
                        Key.DirectionLeft -> playing.skip(-10.0)
                        Key.DirectionRight -> playing.skip(10.0)
                        Key.DirectionUp, Key.DirectionDown, Key.DirectionCenter, Key.Enter -> {}
                        else -> return@onPreviewKeyEvent false
                    }
                    wake()
                    true
                }
                .clickable(remember { MutableInteractionSource() }, null) { if (isShown) isShown = false else wake() }
                .semantics { contentDescription = if (isShown) "Hide the buttons" else "Show the buttons" },
        )
        // On the film, even if a phone is held upright.
        val below = (maxHeight - maxWidth / shape) / 2
        val room = if (!isShown) 24.dp else if (isTv) 156.dp else 116.dp
        Subtitles(playing, Modifier.align(Alignment.BottomCenter).padding(bottom = max(below + 12.dp, room)))
        if (playing.isWaiting && playing.problem.isEmpty()) CircularProgressIndicator(color = Color.White)
        AnimatedVisibility(isShown, enter = fadeIn(), exit = fadeOut()) {
            Controls(playing, pause, home::back, { isChoosing = true }, act)
        }
        if (playing.problem.isNotEmpty()) {
            Column(
                Modifier.widthIn(max = 400.dp).background(colours.surface, Space.card).padding(22.dp).testTag("trouble"),
                Arrangement.spacedBy(14.dp), Alignment.CenterHorizontally,
            ) {
                Text(playing.problem, textAlign = TextAlign.Center)
                MainButton("Try again") { playing.retry() }
            }
        }
    }
    if (isChoosing) {
        Choices(playing) {
            isChoosing = false
            wake()
        }
    }
}

/** The film itself. */
@Composable
private fun Picture(playing: Playing, shape: Float, onShape: (Float) -> Unit) {
    DisposableEffect(Unit) {
        val listener = object : Player.Listener {
            override fun onVideoSizeChanged(videoSize: VideoSize) {
                if (videoSize.height > 0) onShape(videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height)
            }
        }
        playing.player.addListener(listener)
        onDispose { playing.player.removeListener(listener) }
    }
    AndroidView({ SurfaceView(it).also(playing.player::setVideoSurfaceView) }, Modifier.aspectRatio(shape))
}

@Composable
private fun Subtitles(playing: Playing, modifier: Modifier) = Column(
    modifier.padding(horizontal = 28.dp).testTag("subtitles"),
    Arrangement.spacedBy(4.dp), Alignment.CenterHorizontally,
) {
    val look = Modifier.background(Color.Black.copy(alpha = 0.6f), Space.small).padding(10.dp, 3.dp)
    for (said in playing.said) {
        Text(
            said.text, look, Color.White, fontSize = if (isTv) 26.sp else 20.sp, lineHeight = if (isTv) 33.sp else 26.sp,
            fontStyle = if (said.italic) FontStyle.Italic else null, textAlign = TextAlign.Center,
        )
    }
    if (playing.isTextMissing && playing.text != 0L) Text("The subtitles can't be loaded right now.", look, Color.White, style = Words.small)
}

@Composable
private fun Controls(playing: Playing, pause: FocusRequester, onBack: () -> Unit, onChoose: () -> Unit, act: (() -> Unit) -> Unit) {
    val shade = Brush.verticalGradient(0f to Color.Black.copy(alpha = 0.7f), 0.3f to Color.Transparent, 0.6f to Color.Transparent, 1f to Color.Black.copy(alpha = 0.8f))
    Column(Modifier.fillMaxSize().background(shade).safeDrawingPadding().padding(if (isTv) 34.dp else 14.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (!isTv) SignButton(R.drawable.sign_arrow_left, "Close", Color.White, onBack)
            Column(Modifier.padding(start = 6.dp)) {
                Text(playing.film?.item?.title ?: "", color = Color.White, style = Words.section, maxLines = 1)
                playing.film?.item?.let { Text(mediaLabel(it), color = Color.White.copy(alpha = 0.75f), style = Words.small) }
            }
        }
        Spacer(Modifier.weight(1f))
        if (!isTv && playing.problem.isEmpty()) {
            Buttons(playing, pause, onChoose, act, Modifier.align(Alignment.CenterHorizontally))
            Spacer(Modifier.weight(1f))
        }
        Timeline(playing, act)
        if (isTv) Buttons(playing, pause, onChoose, act, Modifier.align(Alignment.CenterHorizontally).padding(top = 10.dp))
    }
}

@Composable
private fun Buttons(playing: Playing, pause: FocusRequester, onChoose: () -> Unit, act: (() -> Unit) -> Unit, modifier: Modifier) =
    Row(modifier, Arrangement.spacedBy(if (isTv) 22.dp else 16.dp), Alignment.CenterVertically) {
        if (playing.subtitles.isNotEmpty() || playing.sounds.size > 1) RoundButton(R.drawable.sign_captions, "Subtitles and sound", onClick = onChoose)
        RoundButton(R.drawable.sign_undo_2, "Back 10 seconds") { act { playing.skip(-10.0) } }
        RoundButton(
            if (playing.isPaused) R.drawable.sign_play else R.drawable.sign_pause, if (playing.isPaused) "Play" else "Pause",
            Modifier.focusRequester(pause), isLarge = true,
        ) { act { playing.toggle() } }
        RoundButton(R.drawable.sign_redo_2, "Forward 30 seconds") { act { playing.skip(30.0) } }
        if (playing.film?.next != null) RoundButton(R.drawable.sign_skip_forward, "Next episode") { act { playing.playNext() } }
    }

@Composable
private fun RoundButton(@DrawableRes sign: Int, name: String, modifier: Modifier = Modifier, isLarge: Boolean = false, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    IconButton(
        onClick, modifier.size(if (isLarge) 66.dp else 50.dp).background(if (isFocused) Color.White else Color.Black.copy(alpha = 0.45f), CircleShape),
        interactionSource = source,
    ) { Sign(sign, name, if (isLarge) 30.dp else 23.dp, if (isFocused) Color.Black else Color.White) }
}

/** Where the film is, and a way to another moment. */
@Composable
private fun Timeline(playing: Playing, act: (() -> Unit) -> Unit) = Row(
    Modifier.fillMaxWidth(), Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
) {
    var chosen by remember { mutableStateOf<Double?>(null) }
    val shown = chosen ?: playing.time
    val length = maxOf(1.0, playing.length)
    Text(formatClock(shown), Modifier.testTag("time"), Color.White, style = Words.small)
    if (!isTv) {
        MomentSlider((shown / length).toFloat(), Modifier.weight(1f), onDone = {
            chosen?.let(playing::seek)
            chosen = null
        }) { share -> act { chosen = share * length } }
    } else {
        val source = remember { MutableInteractionSource() }
        val isFocused by source.collectIsFocusedAsState()
        var steps by remember { mutableIntStateOf(0) }
        LaunchedEffect(chosen) {
            // Goes there once the presses have stopped.
            val to = chosen ?: return@LaunchedEffect
            delay(600)
            playing.seek(to)
            chosen = null
            steps = 0
        }
        Box(
            Modifier.weight(1f).height(26.dp)
                .onPreviewKeyEvent { event ->
                    val way = if (event.key == Key.DirectionLeft) -1 else if (event.key == Key.DirectionRight) 1 else return@onPreviewKeyEvent false
                    if (event.type == KeyEventType.KeyDown) {
                        // The more presses, the larger the steps.
                        val size = if (steps < 4) 10.0 else if (steps < 10) 30.0 else 120.0
                        steps++
                        act { chosen = (shown + way * size).coerceIn(0.0, maxOf(0.0, playing.length - 1)) }
                    }
                    true
                }
                .focusable(interactionSource = source)
                .semantics { contentDescription = "Moment" },
            Alignment.CenterStart,
        ) {
            val bar = Modifier.fillMaxWidth().height(if (isFocused) 10.dp else 5.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.3f))
            Box(if (isFocused) bar.border(1.dp, Color.White, CircleShape) else bar) {
                Box(Modifier.fillMaxHeight().fillMaxWidth((shown / length).toFloat().coerceIn(0f, 1f)).background(colours.lamp))
            }
        }
    }
    Text(formatClock(playing.length), color = Color.White, style = Words.small)
}

/** Subtitles and sound. */
@Composable
private fun Choices(playing: Playing, onClose: () -> Unit) = Paper("Subtitles and sound", onClose) {
    if (playing.subtitles.isNotEmpty()) {
        Heading("Subtitles")
        One("Off", playing.text == 0L) { playing.chooseText(0) }
        for (choice in playing.subtitles) One(choice.label, playing.text == choice.id) { playing.chooseText(choice.id) }
        if (playing.text != 0L) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                val shift = playing.shift
                Text(if (shift == 0.0) "On time" else "${abs(shift)} s ${if (shift < 0) "earlier" else "later"}", Modifier.weight(1f))
                PlainButton("Earlier") { playing.move(-0.25) }
                PlainButton("Later") { playing.move(0.25) }
            }
        }
    }
    if (playing.sounds.size > 1) {
        Heading("Sound")
        for (choice in playing.sounds) One(choice.label, playing.track == choice.id) { playing.chooseTrack(choice.id) }
    }
}

@Composable
private fun One(name: String, isOn: Boolean, onClick: () -> Unit) = Tile(onClick, Modifier.fillMaxWidth(), chosen = isOn, shape = Space.small) {
    Row(Modifier.padding(14.dp), verticalAlignment = Alignment.CenterVertically) {
        Text(name, Modifier.weight(1f))
        if (isOn) Sign(R.drawable.sign_check, size = 20.dp, tint = colours.leaf)
    }
}
