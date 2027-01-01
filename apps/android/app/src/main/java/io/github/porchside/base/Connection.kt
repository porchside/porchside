package io.github.porchside.base

import io.github.porchside.core.Header
import io.github.porchside.core.Http
import io.github.porchside.core.HttpException
import io.github.porchside.core.HttpRequest
import io.github.porchside.core.HttpResponse
import java.io.IOException
import java.util.concurrent.TimeUnit
import javax.net.ssl.SSLException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import okhttp3.Call
import okhttp3.Callback
import okhttp3.CookieJar
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response

/**
 * Sends the core's requests. It leaves cookies and redirects alone, because the
 * core looks after the sign-in, which must not follow a redirect elsewhere.
 */
object Connection : Http {
    val client: OkHttpClient = OkHttpClient.Builder()
        .followRedirects(false)
        .followSslRedirects(false)
        .cookieJar(CookieJar.NO_COOKIES)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(120, TimeUnit.SECONDS)
        .writeTimeout(120, TimeUnit.SECONDS)
        .build()

    override suspend fun send(request: HttpRequest): HttpResponse {
        val seconds = request.seconds.toLong()
        val patient = client.newBuilder()
            .connectTimeout(minOf(seconds, 15), TimeUnit.SECONDS)
            .readTimeout(seconds, TimeUnit.SECONDS)
            .callTimeout(seconds, TimeUnit.SECONDS)
            .build()
        try {
            val body = request.body?.toRequestBody() ?: ByteArray(0).toRequestBody().takeIf { request.method in needsBody }
            val asked = ask(request.address, request.headers).method(request.method, body).build()
            return withContext(Dispatchers.IO) {
                patient.newCall(asked).await().use { answer ->
                    HttpResponse(answer.code.toUShort(), answer.headers.map { (name, value) -> Header(name, value) }, answer.body.bytes())
                }
            }
        } catch (error: CancellationException) {
            throw error
        } catch (_: SSLException) {
            throw HttpException.Untrusted()
        } catch (_: IOException) {
            throw HttpException.NoAnswer()
        } catch (_: IllegalArgumentException) {
            // Not an address at all.
            throw HttpException.NoAnswer()
        }
    }

    private val needsBody = setOf("POST", "PUT", "PATCH")

    fun ask(address: String, headers: List<Header>): Request.Builder =
        headers.fold(Request.Builder().url(address)) { request, header -> request.header(header.name, header.value) }
}

suspend fun Call.await(): Response = suspendCancellableCoroutine { waiting ->
    waiting.invokeOnCancellation { cancel() }
    enqueue(object : Callback {
        override fun onFailure(call: Call, e: IOException) = waiting.resumeWithException(e)

        override fun onResponse(call: Call, response: Response) = waiting.resume(response) { _, _, _ -> response.close() }
    })
}
