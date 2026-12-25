package app.drift.browser

import android.os.Handler
import android.os.Looper
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors

/** Asks the search engine for suggestions: no cookies, no redirects, no waiting around, and only the last of several quick questions. */
class Suggest(private val done: (String, List<String>) -> Unit) {
    private val main = Handler(Looper.getMainLooper())
    @Volatile private var latest = 0

    fun ask(typed: String, url: String) {
        cancel()
        val mine = latest
        main.postDelayed({
            if (mine == latest) thread.execute {
                val words = if (mine == latest) get(url)?.let { Address.suggestions(it, typed) }.orEmpty() else emptyList()
                main.post { if (mine == latest && words.isNotEmpty()) done(typed, words) }
            }
        }, 120)
    }

    fun cancel() { latest++ }

    private companion object { val thread = Executors.newSingleThreadExecutor()!! }

    private fun get(url: String): String? = try {
        val link = URL(url).openConnection() as HttpURLConnection
        try {
            link.connectTimeout = 1500
            link.readTimeout = 1500
            link.instanceFollowRedirects = false
            link.useCaches = false
            link.setRequestProperty("User-Agent", "Mozilla/5.0")
            if (!url.startsWith("https://") || link.responseCode != 200) null
            else link.inputStream.use { input ->
                val body = java.io.ByteArrayOutputStream()
                val part = ByteArray(4096)
                while (body.size() < 65536) { val n = input.read(part); if (n < 0) break; body.write(part, 0, n) }
                body.toString("UTF-8")
            }
        } finally { link.disconnect() }
    } catch (_: Exception) { null }
}
