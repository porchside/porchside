package io.github.porchside.base

import io.github.porchside.core.Header
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.channels.ReceiveChannel
import kotlinx.coroutines.channels.trySendBlocking
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okio.ByteString
import okio.ByteString.Companion.toByteString

/** A connection that stays open, for terminals and screens. */
class Live(address: String, headers: List<Header>) {
    sealed interface News {
        data object Open : News
        class Text(val text: String) : News
        class Data(val bytes: ByteArray) : News

        /** Whether it was open at all. */
        class Closed(val wasOpen: Boolean) : News
    }

    /** With a full channel, the server has to wait. Otherwise a lot of output would fill the memory. */
    private val told = Channel<News>(64)
    val news: ReceiveChannel<News> = told

    private val listener = object : WebSocketListener() {
        private var wasOpen = false

        override fun onOpen(webSocket: WebSocket, response: Response) {
            wasOpen = true
            told.trySendBlocking(News.Open)
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            told.trySendBlocking(News.Text(text))
        }

        override fun onMessage(webSocket: WebSocket, bytes: ByteString) {
            told.trySendBlocking(News.Data(bytes.toByteArray()))
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(1000, null)
            end()
        }

        override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = end()

        private fun end() {
            told.trySendBlocking(News.Closed(wasOpen))
            told.close()
        }
    }

    private val socket = Connection.client.newBuilder()
        .readTimeout(45, TimeUnit.SECONDS)
        // Notices when the way there is gone.
        .pingInterval(20, TimeUnit.SECONDS)
        .build()
        .newWebSocket(Connection.ask(address, headers).build(), listener)

    fun send(text: String) = socket.send(text)

    fun send(bytes: ByteArray) = socket.send(bytes.toByteString())

    fun close() {
        socket.close(1000, null)
        told.cancel()
    }
}
