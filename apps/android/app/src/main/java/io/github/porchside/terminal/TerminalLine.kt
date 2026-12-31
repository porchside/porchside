package io.github.porchside.terminal

import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.porchside.base.Live
import io.github.porchside.core.Device
import io.github.porchside.core.Held
import io.github.porchside.core.Server
import io.github.porchside.core.Terminal
import io.github.porchside.core.TerminalKey
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** A terminal that is open on a device. */
class TerminalLine(private val server: Server, private val device: Device, private val scope: CoroutineScope) {
    var ended by mutableStateOf("")
        private set
    var isOpen by mutableStateOf(false)
        private set

    /** Changes with everything that is new to draw. */
    var version by mutableIntStateOf(0)
        private set

    /** Held until the next key, as on phones nobody can hold two. */
    var held by mutableStateOf(NOTHING)

    var core = Terminal(80u, 24u)
        private set
    private var live: Live? = null
    private var work: Job? = null
    private var size: Pair<UShort, UShort>? = null

    /** The first size opens it. */
    fun fit(columns: Int, rows: Int) {
        if (columns < 2 || rows < 2) return
        val new = minOf(columns, 500).toUShort() to minOf(rows, 300).toUShort()
        if (new == size) return
        val isFirst = size == null
        size = new
        val message = core.resize(new.first, new.second)
        version++
        if (isFirst) open() else live?.send(message)
    }

    fun open() {
        val (columns, rows) = size ?: return
        close()
        core = Terminal(columns, rows)
        ended = ""
        version++
        val live = Live(server.terminalAddress(device.id, columns, rows), server.liveHeaders())
        this.live = live
        work = scope.launch {
            for (news in live.news) hear(news, live)
        }
    }

    private suspend fun hear(news: Live.News, live: Live) {
        when (news) {
            Live.News.Open -> isOpen = true
            is Live.News.Data -> {
                val answer = withContext(Dispatchers.Default) { core.feed(news.bytes) }
                if (answer.isNotEmpty()) live.send(answer)
                version++
            }
            is Live.News.Text -> {}
            is Live.News.Closed -> {
                isOpen = false
                ended = if (news.wasOpen) "The terminal was closed." else server.whyNoTerminal(device.id)
            }
        }
    }

    fun close() {
        isOpen = false
        work?.cancel()
        live?.close()
        live = null
    }

    // What someone types

    private fun send(data: ByteArray) {
        if (data.isNotEmpty()) live?.send(data)
    }

    fun type(text: String, with: Held = held) {
        send(core.typed(text, with))
        letGo()
    }

    fun press(key: TerminalKey, with: Held = held) {
        send(core.key(key, with))
        letGo()
    }

    fun paste(text: String) = send(core.pasted(text))

    fun scroll(rows: Int, column: UShort, row: UShort) {
        send(core.scroll(rows, column, row))
        version++
    }

    private fun letGo() {
        held = NOTHING
        version++
    }

    companion object {
        val NOTHING = Held(shift = false, alt = false, control = false)
    }
}
