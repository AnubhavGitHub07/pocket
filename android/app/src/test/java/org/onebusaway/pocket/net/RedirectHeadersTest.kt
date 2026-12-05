package org.onebusaway.pocket.net

import java.net.URL
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** API keys follow a redirect only on the feed's own server (the core's rule). */
class RedirectHeadersTest {
    private fun sends(from: String, to: String) = sendsHeaders(URL(from), URL(to))

    @Test
    fun theSameOriginKeepsTheKey() {
        assertTrue(sends("https://feeds.example.com/a", "https://feeds.example.com/b"))
        assertTrue(sends("https://FEEDS.example.com/a", "https://feeds.example.com:443/b"))
    }

    @Test
    fun movingUpToHttpsOnTheSameHostKeepsTheKey() {
        assertTrue(sends("http://feeds.example.com/a", "https://feeds.example.com/a"))
    }

    @Test
    fun anotherHostOrPortOrSchemeDoesNot() {
        assertFalse(sends("https://feeds.example.com/a", "https://cdn.example.net/a"))
        assertFalse(sends("https://feeds.example.com/a", "https://feeds.example.com:8443/a"))
        assertFalse(sends("http://feeds.example.com:8080/a", "https://feeds.example.com/a"))
        assertFalse(sends("https://feeds.example.com/a", "http://feeds.example.com/a"))
    }
}
