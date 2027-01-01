package io.github.porchside.screen

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Rect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.getSystemService
import androidx.core.graphics.createBitmap
import io.github.porchside.base.Home
import io.github.porchside.base.Live
import io.github.porchside.base.quietly
import io.github.porchside.base.words
import io.github.porchside.core.Device
import io.github.porchside.core.Fingers
import io.github.porchside.core.Key
import io.github.porchside.core.Screen
import io.github.porchside.core.ScreenNeeds
import io.github.porchside.core.ScreenNews
import io.github.porchside.core.ScreenPart
import io.github.porchside.core.ScreenWay
import io.github.porchside.core.ScreenWays
import io.github.porchside.core.keyForLetter
import io.github.porchside.look.isTv
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The screen of a device while someone uses it. */
class ScreenLine(context: Context, private val home: Home, val device: Device, private val scope: CoroutineScope) {
    enum class Stage { LOOKING, ASKING, OPENING, OPEN, ENDED }

    var stage by mutableStateOf(Stage.LOOKING)
        private set
    var problem by mutableStateOf("")
        private set
    var ways by mutableStateOf<ScreenWays?>(null)
        private set
    var way by mutableStateOf<ScreenWay?>(null)
    var username by mutableStateOf("")
    var password by mutableStateOf("")
    var touchpad by mutableStateOf(isTv)
        private set

    /** The keys that someone holds with the row of keys below the screen. */
    var held by mutableStateOf<List<String>>(emptyList())
        private set

    val core = Screen(1.0, 1.0)
    val fingers = Fingers(core).apply { setTouchpad(touchpad) }

    /** What draws it. */
    var surface: ScreenView? = null
    var picture: Bitmap? = null
        private set
    private val server get() = home.server
    private var live: Live? = null
    private var work: Job? = null

    // Opening

    fun look() = scope.launch {
        stage = Stage.LOOKING
        problem = ""
        try {
            val found = server.screenWays(device.id)
            ways = found
            if (username.isEmpty()) username = found.username
            way = found.ways.firstOrNull()
            if (found.ways.singleOrNull()?.needs == ScreenNeeds.NOTHING) return@launch open()
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            problem = error.words
        }
        stage = Stage.ASKING
    }

    fun open() {
        val way = way ?: return
        close()
        stage = Stage.OPENING
        problem = ""
        val live = Live(server.screenAddress(device.id, way.port), server.liveHeaders())
        this.live = live
        live.send(core.signInMessage(if (way.needs == ScreenNeeds.ACCOUNT) username else "", if (way.needs == ScreenNeeds.NOTHING) "" else password))
        work = scope.launch {
            for (news in live.news) hear(news, live)
        }
    }

    private suspend fun hear(news: Live.News, live: Live) {
        when (news) {
            Live.News.Open -> {}
            is Live.News.Data -> {
                val parts = core.parts(news.bytes)
                picture?.let { withContext(Dispatchers.Default) { draw(parts, it) } }
                surface?.invalidate()
                live.send(core.drawnMessage())
            }
            is Live.News.Text -> when (val told = core.hear(news.text)) {
                is ScreenNews.Size -> {
                    val (width, height) = told.width.toInt() to told.height.toInt()
                    if (picture?.width != width || picture?.height != height) picture = createBitmap(width, height).apply { setHasMipMap(true) }
                    password = ""
                    stage = Stage.OPEN
                    surface?.invalidate()
                }
                is ScreenNews.Pointer -> surface?.show(BitmapFactory.decodeByteArray(told.picture, 0, told.picture.size), told.x.toInt(), told.y.toInt())
                is ScreenNews.Copied -> {
                    // Android doesn't take texts that are too long.
                    quietly { clipboard?.setPrimaryClip(ClipData.newPlainText(device.name, told.text)) }
                    lastCopied = copiedAt
                }
                is ScreenNews.Ended -> end(told.reason, told.signIn)
                ScreenNews.Unknown -> {}
            }
            is Live.News.Closed -> when (stage) {
                Stage.OPEN -> end("The connection was lost.", false)
                Stage.OPENING -> end("The screen couldn't be opened.", false)
                else -> {}
            }
        }
    }

    private fun draw(parts: List<ScreenPart>, on: Bitmap) = synchronized(on) {
        val canvas = Canvas(on)
        for (part in parts) {
            val picture = BitmapFactory.decodeByteArray(part.picture, 0, part.picture.size) ?: continue
            val (x, y) = part.x.toInt() to part.y.toInt()
            canvas.drawBitmap(picture, null, Rect(x, y, x + part.width.toInt(), y + part.height.toInt()), null)
        }
    }

    private fun end(reason: String, asks: Boolean) {
        problem = reason
        stage = if (asks) Stage.ASKING else Stage.ENDED
        password = ""
        held = emptyList()
        picture = null
        surface?.invalidate()
        live?.close()
    }

    /** Lets go of everything that someone holds, here and there. */
    fun letGo() {
        send(core.letGo())
        held = emptyList()
    }

    fun close() {
        letGo()
        work?.cancel()
        live?.close()
        live = null
    }

    // What someone does

    fun send(messages: List<String>) {
        for (message in messages) live?.send(message)
        surface?.invalidate()
    }

    fun toggleTouchpad() {
        touchpad = !touchpad
        fingers.setTouchpad(touchpad)
        surface?.invalidate()
    }

    fun press(vararg keys: Key) {
        send(core.shortcut(keys.toList()))
        for (name in held) hold(name)
    }

    val holds get() = listOf("Ctrl", "Alt", if (device.os == "macos") "Cmd" else "Win")

    fun hold(name: String) {
        val key = MODIFIERS.getValue(name)
        val isHeld = name in held
        held = if (isHeld) held - name else held + name
        send(listOf(core.key(key, !isHeld)))
    }

    fun type(text: String) {
        for ((number, part) in text.split('\n').withIndex()) {
            if (number > 0) press(Key("Enter", "Enter"))
            if (part.isEmpty()) continue
            // With Ctrl or the like, it is a shortcut and not a letter.
            val key = if (held.isEmpty()) null else keyForLetter(part)
            if (key != null) press(key) else send(listOf(core.typeMessage(part)))
        }
    }

    // What was copied

    private val clipboard = context.getSystemService<ClipboardManager>()
    private val app = context.applicationContext
    private val copiedAt get() = clipboard?.primaryClipDescription?.timestamp ?: 0
    private var lastCopied = copiedAt

    private fun copied() = clipboard?.primaryClip?.getItemAt(0)?.coerceToText(app)?.toString()

    /** Sends what was copied here, and then pastes it there. */
    fun paste() {
        if (!bring()) return
        press(if (device.os == "macos") MODIFIERS.getValue("Cmd") else MODIFIERS.getValue("Ctrl"), Key("KeyV", "v"))
    }

    /** Phones tell people when an app reads this, so it only happens if something new was copied. */
    fun bringCopied() {
        if (copiedAt == lastCopied) return
        lastCopied = copiedAt
        bring()
    }

    private fun bring(): Boolean {
        val message = core.copyMessage(copied() ?: return true)
        if (message == null) home.say("This is too much text for ${device.name}. Send it as a file instead.", bad = true)
        else send(listOf(message))
        return message != null
    }

    private companion object {
        val MODIFIERS = mapOf(
            "Ctrl" to Key("ControlLeft", "Control"), "Alt" to Key("AltLeft", "Alt"),
            "Win" to Key("MetaLeft", "Meta"), "Cmd" to Key("MetaLeft", "Meta"),
        )
    }
}
