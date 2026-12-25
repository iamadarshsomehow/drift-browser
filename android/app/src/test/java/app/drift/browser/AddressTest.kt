package app.drift.browser

import app.drift.browser.Address.Keyword
import org.junit.Assert.*
import org.junit.Test

/** The cases of src/address.rs, then Android's own. */
class AddressTest {
    @Test fun addressesOpen() {
        for ((typed, url) in listOf(
            "example.com" to "https://example.com",
            " example.com/a?b=c " to "https://example.com/a?b=c",
            "HTTP://Example.com" to "HTTP://Example.com",
            "localhost:8770/a" to "http://localhost:8770/a",
            "192.168.1.1" to "http://192.168.1.1",
            "b\u00fccher.de" to "https://b\u00fccher.de",
            "site.xn--p1ai" to "https://site.xn--p1ai",
            "example.com." to "https://example.com.",
        )) assertEquals(typed, url, Address.toUrl(typed))
    }

    @Test fun everythingElseIsASearch() {
        for (typed in listOf("", "cats", "node.js", "what is example.com", "javascript:alert(1)", "file:///c:/x", "data:text/html,x", "999.1.1.1", "3.14", "a..b", "example.com:99999", "http://", "c:\\x", "me@example", "about:blank"))
            assertNull(typed, Address.toUrl(typed))
        assertEquals("https://www.google.com/search?q=a%20b%26c%2F%C3%A9", Address.search(Address.engine("google", ""), " a b&c/\u00e9 "))
    }

    @Test fun hostsAreTheRealOnes() {
        assertEquals("evil.com", Address.host("https://google.com@evil.com/x"))
        assertEquals("evil.com", Address.host("https://evil.com\\@google.com"))
        assertEquals("[::1]", Address.host("http://[::1]:80/"))
        assertTrue(!Address.isWeb("file:///c:/x") && !Address.isWeb("https://") && !Address.isWeb("https://a b"))
        assertEquals("Not secure: a.com - google.com", Address.windowTitle("http://a.com/", "google.com"))
        assertEquals("localhost", Address.windowTitle("http://localhost:1/", ""))
        assertEquals("Not secure: 127.evil.com", Address.windowTitle("http://127.evil.com/", ""))
        assertEquals("Drift", Address.windowTitle("", ""))
        assertEquals("about:", Address.windowTitle("about:blank", ""))
    }

    @Test fun customEngines() {
        assertEquals("https://a.com/?q=%s", Address.engine("custom", "a.com/?q={searchTerms}"))
        for (bad in listOf("", "a.com", "javascript:%s", "https://%s.com/", "https://%s@a.com%s")) assertFalse(bad, Address.accepts(Address.written(bad)))
        assertEquals(Address.engine("google", ""), Address.engine("custom", "https://%s.com/"))
        assertNull(Address.suggestEngine("custom", "http://a.com/%s"))
        val list = listOf(Keyword("yt", "youtube.com/results?search_query=%s"))
        assertEquals("cats and dogs", Address.keyword("YT  cats and dogs", list)!!.second)
        assertTrue(Address.keyword("yt", list) == null && Address.keyword("ytx cats", list) == null)
    }

    @Test fun privateTextIsNotSent() {
        for (ok in listOf("cats", "how tall is everest", "c++ map", "what is 2.5 inches")) assertTrue(ok, Address.sendable(ok))
        for (no in listOf("", "example.com", "foo.txt", "/etc/passwd", "~/x", "c:\\users", "c:/users", "me@mail.com", "write to me@mail.com", "mailto:a", "hunter2hunter2", "4111-1111-1111", "my key AIzaabcdefghijklmnopqrstu", "a\nb"))
            assertFalse(no, Address.sendable(no))
        assertFalse(Address.sendable("a ".repeat(60)))
    }

    @Test fun suggestionAnswers() {
        assertEquals(listOf("cat", "car"), Address.suggestions("""["ca",["ca","cat","Cat","",3,"car"]]""", "ca"))
        assertTrue(Address.suggestions("<html>", "ca").isEmpty() && Address.suggestions("[1]", "ca").isEmpty())
    }

    @Test fun clickIds() {
        assertEquals("https://a.com/?x=1#f", Address.withoutClickIds("https://a.com/?x=1&gclid=2#f"))
        assertEquals("https://a.com/", Address.withoutClickIds("https://a.com/?FBCLID=2"))
        assertNull(Address.withoutClickIds("https://a.com/?utm_source=2"))
        assertNull(Address.withoutClickIds("https://a.com/?sig=1&gclid=2"))
        assertNull(Address.withoutClickIds("https://a.com/#?gclid=2"))
    }

    @Test fun localPlaces() {
        assertTrue(Address.isLocal("localhost") && Address.isLocal("10.0.0.1") && Address.isLocal("nas") && Address.isLocal("x.test") && !Address.isLocal("a.com"))
        assertTrue(Address.isLoopback("127.0.0.1") && !Address.isLoopback("127.0.0.1.evil.com"))
    }

    @Test fun httpsFirst() {
        assertEquals("https://a.com/x", Address.upgraded("HTTP://a.com/x"))
        for (no in listOf("https://a.com/", "http://a.com:81/", "http://10.0.0.1/", "http://nas/", "http://me@a.com/", "about:blank")) assertNull(no, Address.upgraded(no))
    }

    @Test fun origins() {
        assertEquals("https://a.com", Address.origin("https://a.com/x?y"))
        assertEquals("http://a.com:81", Address.origin("http://google.com@a.com:81/x"))
        assertEquals("http://[::1]:80", Address.origin("http://[::1]:80/"))
        assertNull(Address.origin("about:blank"))
    }
}
