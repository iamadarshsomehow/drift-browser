package app.drift.browser

import org.json.JSONArray
import org.json.JSONException

/** What typed text means, and what may be read out of an address. A port of src/address.rs; keep the two alike. */
object Address {
    val ENGINES = listOf("google", "duckduckgo", "bing", "ecosia", "startpage", "kagi", "brave", "qwant", "custom")

    /** A word before a search that sends it to one site: "yt cats". */
    data class Keyword(val keyword: String, val template: String)

    // Rust's char classes, which Kotlin's own differ from in small ways.
    private fun space(c: Int) = c in 9..13 || c == 0x85 || Character.isSpaceChar(c)
    private fun control(c: Int) = Character.isISOControl(c)
    private fun letter(c: Int) = Character.isAlphabetic(c)
    private fun number(c: Int) = Character.getType(c).toByte().let { it == Character.DECIMAL_DIGIT_NUMBER || it == Character.LETTER_NUMBER || it == Character.OTHER_NUMBER }
    private fun plain(c: Int) = c in 48..57 || c in 65..90 || c in 97..122
    private fun digits(s: String) = s.all { it in '0'..'9' }
    private fun String.points(): IntArray = codePoints().toArray()
    private fun String.any(test: (Int) -> Boolean) = points().any(test)
    private fun String.every(test: (Int) -> Boolean) = points().all(test)
    private fun String.size() = codePointCount(0, length)
    private fun trim(s: String) = s.trim { space(it.code) }
    private fun words(s: String) = s.split(*s.filter { space(it.code) }.toSet().toCharArray().ifEmpty { charArrayOf(' ') }).filter { it.isNotEmpty() }
    private fun CharArray.ifEmpty(other: () -> CharArray) = if (isEmpty()) other() else this
    private fun String.upTo(vararg ends: Char) = indexOfAny(ends).let { if (it < 0) this else substring(0, it) }

    /** Scheme and host, lower case. The host is what follows the last `@`, as the engine reads it. */
    fun split(url: String): Pair<String, String>? {
        val colon = url.indexOf(':')
        if (colon < 1) return null
        val scheme = url.substring(0, colon)
        if (scheme[0] !in 'a'..'z' && scheme[0] !in 'A'..'Z' || !scheme.every { plain(it) || it.toChar() in "+-." }) return null
        val rest = url.substring(colon + 1)
        if (!rest.startsWith("//")) return scheme.lowercase() to ""
        val host = rest.substring(2).upTo('/', '\\', '?', '#').substringAfterLast('@')
        val name = if (host.startsWith("[")) host.indexOf(']').let { if (it < 0) host else host.substring(0, it + 1) } else host.upTo(':')
        return scheme.lowercase() to name.lowercase()
    }

    fun host(url: String) = split(url)?.second ?: ""

    fun isWeb(url: String) = !url.any { space(it) || control(it) } && split(url).let { it != null && (it.first == "http" || it.first == "https") && it.second.isNotEmpty() }

    fun isLoopback(host: String) = host == "localhost" || host.endsWith(".localhost") || host == "[::1]" || isIpv4(host) && host.startsWith("127.")

    /** Places that rarely have https and are left as typed. */
    fun isLocal(host: String) = isLoopback(host) || isIpv4(host) || host.startsWith("[") || '.' !in host || listOf(".test", ".local", ".internal", ".home.arpa").any { host.endsWith(it) }

    private fun isIpv4(host: String) = host.split('.').let { parts -> parts.size == 4 && parts.all { it.length in 1..3 && digits(it) && it.toInt() < 256 } }

    // Words like "node.js" are searches, not websites.
    private val NOT_SITES = setOf("js", "ts", "txt", "exe", "dll", "cs", "cpp", "json", "html", "css", "pdf", "png", "jpg", "docx", "xlsx")

    /** The address for text that is one. Everything else, including `javascript:` and `file:`, is a search. */
    fun toUrl(typed: String): String? {
        val text = trim(typed)
        if (text.isEmpty() || text.any { space(it) || control(it) }) return null
        val lower = text.lowercase()
        if (lower.startsWith("http://") || lower.startsWith("https://")) return text.takeIf { isWeb(it) }
        var site = text.upTo('/', '?', '#')
        val colon = site.lastIndexOf(':')
        if (colon >= 0) {
            val port = site.substring(colon + 1)
            if (port.isEmpty() || !digits(port) || port.trimStart('0').let { it.length > 5 || it.isNotEmpty() && it.toInt() > 65535 }) return null
            site = site.substring(0, colon)
        }
        site = site.removeSuffix(".").lowercase()
        if (site == "localhost" || isIpv4(site)) return "http://$text"
        val labels = site.split('.')
        val last = labels.last()
        val named = last.size() > 1 && last.every(::letter) || last.startsWith("xn--")
        val fine = labels.all { l -> l.isNotEmpty() && l.every { letter(it) || number(it) || it == '-'.code || it == '_'.code } }
        return if (labels.size > 1 && named && fine && last !in NOT_SITES) "https://$text" else null
    }

    /** What stands for a page. The real host always comes first, because pages choose their own titles. */
    fun windowTitle(url: String, title: String): String {
        val name = shown(url).let { if (it.insecure) "Not secure: ${it.name}" else it.name }
        if (name.isEmpty()) return "Drift"
        val clean = clean(title)
        return if (clean.isEmpty() || title == url) name else "$name - $clean"
    }

    data class Shown(val name: String, val insecure: Boolean)

    /** The name in the address pill, and whether anybody on the way can read the page. */
    fun shown(url: String): Shown {
        val (scheme, host) = split(url) ?: return Shown("", false)
        return Shown(host.ifEmpty { "$scheme:" }, scheme == "http" && !isLoopback(host))
    }

    fun clean(title: String): String = title.filterNot { control(it.code) || turns(it) }.take(300)

    /** Marks that turn the direction of writing, and so can make a name read as another. */
    private fun turns(c: Char) = c == '\u061C' || c in '\u200E'..'\u200F' || c in '\u202A'..'\u202E' || c in '\u2066'..'\u2069'

    /** A long host without its beginning: the end is what says whose site it is. */
    fun tail(host: String) = if (host.length <= 38) host else "\u2026" + host.takeLast(37)

    /** An address for one line, its host cut that way. */
    fun brief(url: String): String {
        val host = host(url)
        return (if (host.length <= 38) url else tail(host) + url.substringAfter(host, "")).take(300)
    }

    /** A file's name without anything that hides what it is. */
    fun fileName(name: String) = name.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_").replace(Regex("\\p{Cf}"), "").trimStart('.').takeLast(120).ifEmpty { "download" }

    // ---------- Search engines ----------

    /** A custom engine as people bring it: with `{searchTerms}`, or without its https://. */
    fun written(template: String): String {
        val text = trim(template).replace("{searchTerms}", "%s")
        return if (text.isEmpty() || "://" in text) text else "https://$text"
    }

    /** http or https, with the words after the host, where they can't decide which site is asked. */
    fun accepts(template: String): Boolean {
        val site = template.split('/', '\\', '?', '#').getOrElse(2) { "" }
        return "%s" in template && isWeb(template.replace("%s", "a")) && '%' !in site
    }

    fun acceptsKeyword(k: Keyword): Boolean {
        val word = trim(k.keyword)
        return word.isNotEmpty() && !word.any(::space) && accepts(written(k.template)) && k.template.split("%s").size + k.template.split("{searchTerms}").size - 2 == 1
    }

    fun engine(name: String, custom: String): String = when (name) {
        "duckduckgo" -> "https://duckduckgo.com/?q=%s"
        "bing" -> "https://www.bing.com/search?q=%s"
        "ecosia" -> "https://www.ecosia.org/search?q=%s"
        "startpage" -> "https://www.startpage.com/sp/search?query=%s"
        "kagi" -> "https://kagi.com/search?q=%s"
        "brave" -> "https://search.brave.com/search?q=%s"
        "qwant" -> "https://www.qwant.com/?q=%s"
        "custom" -> written(custom).takeIf(::accepts)
        else -> null
    } ?: "https://www.google.com/search?q=%s"

    fun suggestEngine(name: String, custom: String): String? = when (name) {
        "google" -> "https://suggestqueries.google.com/complete/search?client=firefox&ie=utf-8&oe=utf-8&q=%s"
        "duckduckgo" -> "https://duckduckgo.com/ac/?q=%s&type=list"
        "bing" -> "https://www.bing.com/osjson.aspx?query=%s"
        "ecosia" -> "https://ac.ecosia.org/autocomplete?q=%s&type=list"
        "startpage" -> "https://www.startpage.com/osuggestions?q=%s"
        "kagi" -> "https://kagi.com/api/autosuggest?q=%s"
        "brave" -> "https://search.brave.com/api/suggest?q=%s"
        "qwant" -> "https://api.qwant.com/api/suggest/?q=%s&client=opensearch"
        else -> written(custom).takeIf { accepts(it) && it.lowercase().startsWith("https://") }
    }

    fun search(template: String, words: String): String {
        val escaped = trim(words).toByteArray().joinToString("") { b ->
            val c = b.toInt() and 255
            if (plain(c) || c.toChar() in "-._~") c.toChar().toString() else "%" + c.toString(16).uppercase().padStart(2, '0')
        }
        return template.replace("%s", escaped)
    }

    /** "yt cats": the shortcut named and the words after it. */
    fun keyword(text: String, list: List<Keyword>): Pair<Keyword, String>? {
        val typed = trim(text)
        val gap = typed.indexOfFirst { space(it.code) }
        if (gap < 0) return null
        val word = typed.substring(0, gap).lowercase()
        val k = list.firstOrNull { trim(it.keyword).lowercase() == word && acceptsKeyword(it) } ?: return null
        return k to trim(typed.substring(gap))
    }

    // ---------- Suggestions ----------

    /** Whether these words may be sent to a search engine while they are still being typed. */
    fun sendable(typed: String): Boolean {
        val text = trim(typed)
        if (text.isEmpty() || text.size() > 80 || text.indexOfAny(charArrayOf('\n', '\r', '\\')) >= 0 || toUrl(text) != null) return false
        val parts = words(text)
        val first = parts.firstOrNull() ?: ""
        if (listOf("/", "~", "./", "../").any { first.startsWith(it) }) return false
        // A scheme of any kind: mailto:x, javascript:..., c:/...
        val colon = first.indexOf(':')
        if (colon in 1 until first.length - 1) {
            val scheme = first.substring(0, colon)
            if (letter(scheme.codePointAt(0)) && scheme.every { letter(it) || number(it) || it == '+'.code || it == '-'.code || it == '.'.code }) return false
        }
        val alone = !text.any(::space)
        return !(alone && ('.' in text || '/' in text)) && parts.none { '@' in it && '.' in it || secretLike(it) }
    }

    /** A long run mixing letters and digits, a long number, or a key's encoding. */
    private fun secretLike(token: String): Boolean {
        val n = token.size()
        val digits = token.any(::number)
        return n >= 12 && token.any(::letter) && digits ||
            n >= 9 && digits && token.every { number(it) || it == '-'.code } ||
            n >= 24 && token.every { plain(it) || it < 128 && it.toChar() in "+/=_-" }
    }

    /** The words in an OpenSearch answer, `["asked", ["one", "two"]]`. */
    fun suggestions(body: String, asked: String): List<String> {
        val list = try { JSONArray(body).optJSONArray(1) } catch (_: JSONException) { null } ?: return emptyList()
        val seen = hashSetOf(trim(asked).lowercase())
        val out = ArrayList<String>()
        for (i in 0 until list.length()) {
            val word = trim(list.opt(i) as? String ?: continue)
            if (word.isEmpty() || word.size() > 200 || word.any(::control) || !seen.add(word.lowercase())) continue
            out += word
            if (out.size == 6) break
        }
        return out
    }

    // ---------- Click trackers, https ----------

    val CLICK_IDS = listOf("fbclid", "gclid", "dclid", "gbraid", "wbraid", "msclkid", "yclid", "twclid", "ttclid", "mc_eid", "igshid", "igsh", "_hsenc", "_hsmi", "mkt_tok")
    val SIGNED = listOf("x-amz-signature", "x-goog-signature", "signature", "sig")

    /** The address without the ids ad networks add, or null when there are none. Signed addresses are left alone. */
    fun withoutClickIds(url: String): String? {
        val page = url.substringBefore('#')
        val fragment = url.substring(page.length)
        val mark = page.indexOf('?')
        if (mark < 0) return null
        val pieces = page.substring(mark + 1).split('&')
        fun name(piece: String) = piece.substringBefore('=').lowercase()
        if (pieces.any { name(it) in SIGNED }) return null
        val kept = pieces.filter { name(it) !in CLICK_IDS }
        if (kept.size == pieces.size) return null
        return page.substring(0, mark) + (if (kept.isEmpty()) "" else "?" + kept.joinToString("&")) + fragment
    }

    /** The https version worth trying first. Null for local places, and where a port says which service is meant. */
    fun upgraded(url: String): String? {
        val (scheme, host) = split(url) ?: return null
        if (scheme != "http" || !isWeb(url) || isLocal(host)) return null
        val site = url.substring(7).upTo('/', '\\', '?', '#')
        return if (':' in site || '@' in site) null else "https" + url.substring(4)
    }

    /** Scheme, host and port as the engine writes them, for things kept per site. Null for anything but web pages. */
    fun origin(url: String): String? {
        if (!isWeb(url)) return null
        val (scheme, host) = split(url)!!
        val port = url.substring(scheme.length + 3).upTo('/', '\\', '?', '#').substringAfterLast('@').removePrefix(host)
        return "$scheme://$host" + if (port.matches(Regex(":\\d{1,5}"))) port else ""
    }
}
