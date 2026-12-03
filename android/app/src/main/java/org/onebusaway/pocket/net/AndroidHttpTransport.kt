package org.onebusaway.pocket.net

import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import org.onebusaway.pocket.BuildConfig
import org.onebusaway.pocket.core.HttpRequest
import org.onebusaway.pocket.core.HttpResponse
import org.onebusaway.pocket.core.HttpTransport
import org.onebusaway.pocket.core.TransportException

/**
 * Fetches feeds for the Rust core with Android's own HTTP stack, whose TLS
 * (Conscrypt) Google keeps patched and which trusts the phone's certificate
 * store. The core can't bring TLS of its own here: see
 * crates/oba-pocket-ffi/src/transport.rs. Installed once, at launch, with
 * `setHttpTransport`.
 */
class AndroidHttpTransport : HttpTransport {
    override fun send(request: HttpRequest): HttpResponse {
        val connection = try {
            URL(request.url).openConnection() as HttpURLConnection
        } catch (e: Exception) {
            throw TransportException.Offline(e.toString())
        }
        try {
            connection.instanceFollowRedirects = true
            connection.connectTimeout = CONNECT_TIMEOUT_MS
            // Real-time: a rider is waiting. The static zip: no overall
            // limit, but a read that stalls this long fails.
            connection.readTimeout = if (request.realtime) REALTIME_TIMEOUT_MS else STALL_TIMEOUT_MS
            connection.setRequestProperty("User-Agent", "oba-pocket-android/${BuildConfig.VERSION_NAME}")
            for (header in request.headers) {
                connection.setRequestProperty(header.name, header.value)
            }
            val status = connection.responseCode
            val stream = if (status in 200..299) connection.inputStream else null
            // With transparent gzip, Android drops Content-Length (it
            // counted the compressed bytes): -1, unknown.
            val length = connection.contentLengthLong.takeIf { it >= 0 && stream != null }
            return Response(connection, status.toUShort(), length?.toULong(), stream)
        } catch (e: IOException) {
            connection.disconnect()
            throw TransportException.Offline(e.toString())
        }
    }

    private class Response(
        private val connection: HttpURLConnection,
        private val status: UShort,
        private val length: ULong?,
        private val stream: InputStream?,
    ) : HttpResponse {
        override fun status(): UShort = status

        override fun contentLength(): ULong? = length

        override fun read(maxBytes: UInt): ByteArray {
            val input = stream ?: return ByteArray(0)
            val buffer = ByteArray(maxBytes.toInt())
            val n = try {
                input.read(buffer)
            } catch (e: IOException) {
                connection.disconnect()
                throw TransportException.Offline(e.toString())
            }
            if (n < 0) {
                connection.disconnect()
                return ByteArray(0)
            }
            return buffer.copyOf(n)
        }
    }

    private companion object {
        const val CONNECT_TIMEOUT_MS = 15_000
        const val REALTIME_TIMEOUT_MS = 20_000
        const val STALL_TIMEOUT_MS = 60_000
    }
}
