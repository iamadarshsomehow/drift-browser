package app.drift.browser

import org.json.JSONArray
import org.json.JSONObject

/** History, and what is kept for each site: hidden things, text size and permissions. No Android calls. */
class Store(private val disk: Disk) {
    class Place(val url: String, val title: String, val visits: Int, val last: Long)

    private val places: LinkedHashMap<String, Place> = disk.load("history.json") { text ->
        val list = JSONArray(text)
        val all = LinkedHashMap<String, Place>()
        for (i in 0 until list.length()) list.optJSONObject(i)?.let {
            val url = it.optString("url")
            if (Address.isWeb(url)) all[url] = Place(url, it.optString("title"), it.optInt("visits", 1), it.optLong("last"))
        }
        all
    } ?: LinkedHashMap()

    /** Site to selectors; site to text size; site to what it may use. */
    private val sites: JSONObject = disk.load("sites.json") { JSONObject(it) } ?: JSONObject()

    // ---------- History ----------

    fun visit(url: String, now: Long) {
        if (!Address.isWeb(url) || url.length > 4000) return
        val old = places.remove(url)
        places[url] = Place(url, old?.title ?: "", (old?.visits ?: 0) + 1, now)
        while (places.size > 3000) places.remove(places.keys.first())
        saveHistory()
    }

    fun title(url: String, title: String) {
        val old = places[url] ?: return
        if (old.title == title) return
        places[url] = Place(url, title, old.visits, old.last)
        saveHistory()
    }

    fun forget(url: String) { if (places.remove(url) != null) saveHistory() }
    fun clearHistory() { places.clear(); saveHistory() }

    private fun saveHistory() {
        val now = places.values.toList()
        disk.save("history.json", 3000) {
            JSONArray().also { list -> for (p in now) list.put(JSONObject().put("url", p.url).put("title", p.title).put("visits", p.visits).put("last", p.last)) }.toString()
        }
    }

    /** Newest first. */
    fun recent(count: Int) = places.values.reversed().take(count)

    /** Places with every word typed; the ones whose address starts that way first, then the most visited. */
    fun match(typed: String, count: Int): List<Place> {
        val q = typed.trim().lowercase()
        if (q.isEmpty()) return recent(count)
        val start = bare(q)
        val words = q.split(Regex("\\s+"))
        return places.values.mapNotNull { p ->
            val url = p.url.lowercase()
            val text = url + " " + p.title.lowercase()
            when {
                start.isNotEmpty() && bare(url).startsWith(start) -> 1 to p
                words.all { it in text } -> 0 to p
                else -> null
            }
        }.sortedWith(compareByDescending<Pair<Int, Place>> { it.first }.thenByDescending { it.second.visits }.thenByDescending { it.second.last }).take(count).map { it.second }
    }

    private fun bare(url: String) = url.removePrefix("https://").removePrefix("http://").removePrefix("www.")

    // ---------- Sites ----------

    private fun part(name: String) = sites.optJSONObject(name) ?: JSONObject().also { sites.put(name, it) }
    private fun saveSites() { val text = sites.toString(); disk.save("sites.json") { text } }

    fun hidden(): Map<String, List<String>> = part("hidden").let { all -> all.keys().asSequence().associateWith { hidden(it) }.filterValues { it.isNotEmpty() } }
    fun hidden(origin: String): List<String> = part("hidden").optJSONArray(origin).let { a -> if (a == null) emptyList() else (0 until a.length()).mapNotNull { a.opt(it) as? String } }
    fun hide(origin: String, selector: String) {
        part("hidden").put(origin, JSONArray((hidden(origin) + selector).distinct().takeLast(200)))
        saveSites()
    }
    fun unhide(origin: String) { part("hidden").remove(origin); saveSites() }

    fun zoom(host: String): Double? = part("zoom").optDouble(host).takeIf { it in 0.5..3.0 }
    fun zoom(host: String, to: Double?) { if (to == null) part("zoom").remove(host) else part("zoom").put(host, to); saveSites() }

    fun allowed(origin: String, what: String): Boolean? = part("allowed").optJSONObject(origin)?.opt(what) as? Boolean
    fun allow(origin: String, what: String, yes: Boolean) {
        val all = part("allowed")
        all.put(origin, (all.optJSONObject(origin) ?: JSONObject()).put(what, yes))
        saveSites()
    }
    fun answers(): Map<String, Map<String, Boolean>> = part("allowed").let { all ->
        all.keys().asSequence().toList().sorted().associateWith { o -> all.optJSONObject(o).let { a -> a?.keys()?.asSequence()?.associateWith { a.optBoolean(it) } ?: emptyMap() } }
    }
    fun forgetAnswers(origin: String?) { if (origin == null) sites.remove("allowed") else part("allowed").remove(origin); saveSites() }

    fun clearSiteNotes() { sites.remove("hidden"); sites.remove("zoom"); saveSites() }
}
