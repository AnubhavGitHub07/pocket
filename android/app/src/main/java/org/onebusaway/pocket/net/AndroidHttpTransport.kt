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
import org.onebusaway.pocket.core.redirectKeepsHeaders

/**
 * Fetches feeds for the Rust core with Android's own HTTP stack, whose TLS
 * (Conscrypt) Google keeps patched and which trusts the phone's certificate
 * store. The core can't bring TLS of its own here: see
 * crates/oba-pocket-ffi/src/transport.rs. Installed once, at launch, with
 * `setHttpTransport`.
 */
class AndroidHttpTransport : HttpTransport {
    override fun send(request: HttpRequest): HttpResponse {
        // Real-time: a rider is waiting, so give up after about 20 seconds
        // in all (as the core's own HTTP does), not 20 seconds per read.
        val deadline = if (request.realtime) System.nanoTime() + REALTIME_TIMEOUT_MS * 1_000_000L else null
        val start = try {
            URL(request.url)
        } catch (e: Exception) {
            throw TransportException.Offline(e.toString())
        }
        var url = start
        var redirects = 0
        while (true) {
            val connection = try {
                url.openConnection() as HttpURLConnection
            } catch (e: Exception) {
                throw TransportException.Offline(e.toString())
            }
            try {
                // Followed here: Android's own following won't go from
                // http:// to https://, a common move for feed links.
                connection.instanceFollowRedirects = false
                connection.connectTimeout = CONNECT_TIMEOUT_MS
                // Real-time: a rider is waiting. The static zip: no overall
                // limit, but a read that stalls this long fails.
                connection.readTimeout = if (request.realtime) REALTIME_TIMEOUT_MS else STALL_TIMEOUT_MS
                connection.setRequestProperty("User-Agent", "oba-pocket-android/${BuildConfig.VERSION_NAME}")
                // API keys go only to the feed's own server, not to a host
                // a redirect names.
                if (sendsHeaders(start, url)) {
                    for (header in request.headers) {
                        connection.setRequestProperty(header.name, header.value)
                    }
                }
                // If-None-Match and the like: nothing secret, so every hop.
                for (header in request.conditionalHeaders) {
                    connection.setRequestProperty(header.name, header.value)
                }
                val status = connection.responseCode
                if (status in REDIRECT_STATUSES && redirects < MAX_REDIRECTS) {
                    // A Location that won't parse is the server's fault: its
                    // status is returned, not a connection failure.
                    val next = connection.getHeaderField("Location")?.let { runCatching { URL(url, it) }.getOrNull() }
                    // Up to https:// or along the same scheme; never down
                    // to http://, which would send the API key in the clear.
                    val allowed = next != null &&
                        (next.protocol == url.protocol || (url.protocol == "http" && next.protocol == "https"))
                    if (allowed) {
                        connection.disconnect()
                        checkDeadline(deadline)
                        url = next!!
                        redirects += 1
                        continue
                    }
                }
                val stream = if (status in 200..299) connection.inputStream else null
                // An error status has no body the core reads: let the
                // connection go now, not when it's garbage collected.
                if (stream == null) connection.disconnect()
                // With transparent gzip, Android drops Content-Length (it
                // counted the compressed bytes): -1, unknown.
                val length = connection.contentLengthLong.takeIf { it >= 0 && stream != null }
                return Response(connection, status.toUShort(), length?.toULong(), stream, deadline)
            } catch (e: IOException) {
                connection.disconnect()
                throw TransportException.Offline(e.toString())
            } catch (e: TransportException) {
                connection.disconnect()
                throw e
            }
        }
    }

    private class Response(
        private val connection: HttpURLConnection,
        private val status: UShort,
        private val length: ULong?,
        private val stream: InputStream?,
        /** When a real-time fetch gives up, as `System.nanoTime`. */
        private val deadline: Long?,
    ) : HttpResponse {
        override fun status(): UShort = status

        override fun contentLength(): ULong? = length

        // The core asks only of a 2xx response, whose connection is still open.
        override fun header(name: String): String? = connection.getHeaderField(name)

        override fun read(maxBytes: UInt): ByteArray {
            val input = stream ?: return ByteArray(0)
            val buffer = ByteArray(maxBytes.toInt())
            val n = try {
                checkDeadline(deadline)
                input.read(buffer)
            } catch (e: IOException) {
                connection.disconnect()
                throw TransportException.Offline(e.toString())
            } catch (e: TransportException) {
                connection.disconnect()
                throw e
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
        const val MAX_REDIRECTS = 10
        val REDIRECT_STATUSES = setOf(301, 302, 303, 307, 308)

        fun checkDeadline(deadline: Long?) {
            if (deadline != null && System.nanoTime() - deadline > 0) {
                throw TransportException.Offline("timed out")
            }
        }
    }
}

/**
 * Whether a request to [at], reached by redirects from [start], gets the
 * feed's custom headers: the core's rule, so the platforms agree.
 */
internal fun sendsHeaders(start: URL, at: URL): Boolean =
    start.toString().let { it == at.toString() || redirectKeepsHeaders(it, at.toString()) }
