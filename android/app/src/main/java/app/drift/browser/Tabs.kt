package app.drift.browser

import org.json.JSONArray
import org.json.JSONObject

/** A tab as Drift knows it. A `secret` one is private: nothing of it is ever written down. `url` is only ever the address of a page that really arrived; empty for a blank tab. */
class Tab(val id: Int, var url: String = "", var title: String = "", val secret: Boolean = false) {
    /** The address asked for that hasn't arrived. Kept so it isn't lost, and never shown as where the tab is. */
    var wanted = ""
    var pinned = false
    /** Where a pinned tab starts again after it was put away. */
    var pin = ""
    /** The tab whose page opened this one, or 0. */
    var opener = 0
    var used = 0L
    var desktop = false
    /** Came from another app: Back returns there. */
    var visitor = false
}

/** The row of tabs: order, which one is in front, and the ones just closed. No Android calls. */
class Tabs {
    class Closed(val url: String, val title: String)

    val all = ArrayList<Tab>()
    val closed = ArrayList<Closed>()
    var active = 0
        private set
    private var last = 0

    /** Two tabs on screen together, the first above or to the left, and how much of the room it has. */
    var pair: Pair<Int, Int>? = null
        private set
    var ratio = 0.5f
        set(to) { field = if (to.isNaN()) 0.5f else to.coerceIn(0.2f, 0.8f) }

    /** The tab on screen beside the one in front, if any. */
    val mate get() = pair?.let { (a, b) -> when (active) { a -> find(b); b -> find(a); else -> null } }
    fun split(first: Int, second: Int): Boolean {
        if (first == second || find(first) == null || find(second) == null) return false
        if (pair?.toList()?.toSet() != setOf(first, second)) ratio = 0.5f
        pair = first to second
        return true
    }
    fun unsplit() { pair = null }
    fun swap() { pair = pair?.let { (a, b) -> b to a }; ratio = 1 - ratio }
    private fun untie(id: Int) { if (pair?.let { it.first == id || it.second == id } == true) pair = null }

    /** The next tab in the row that isn't on screen already. */
    fun beyond(way: Int): Tab? {
        var at = all.indexOfFirst { it.id == active }
        if (at < 0) return null
        do at += way while (all.getOrNull(at).let { it != null && it.id == mate?.id })
        return all.getOrNull(at)
    }

    val front get() = all.firstOrNull { it.id == active }
    fun find(id: Int) = all.firstOrNull { it.id == id }

    fun add(place: String, url: String = "", title: String = "", now: Long, secret: Boolean = false): Tab {
        val tab = Tab(++last, url, title, secret || Fortress.ON)
        tab.used = now
        val pins = all.count { it.pinned }
        val here = all.indexOfFirst { it.id == active }
        all.add(when (place) { "top" -> pins; "next" -> if (here < 0) all.size else maxOf(here + 1, pins); else -> all.size }, tab)
        return tab
    }

    fun activate(id: Int, now: Long): Boolean {
        front?.used = now
        mate?.used = now
        val tab = find(id) ?: return false
        active = id
        tab.used = now
        mate?.used = now
        return true
    }

    /** Closes a tab, or puts a pinned one's page away. Returns the tab to go to: null means a new blank one. */
    fun close(id: Int, goesBack: Boolean): Tab? {
        val at = all.indexOfFirst { it.id == id }
        if (at < 0) return front
        val tab = all[at]
        remember(tab)
        val wasFront = id == active
        val beside = if (wasFront) mate else null
        untie(id)
        val others = all.filter { it.id != id }
        if (tab.pinned) { tab.url = tab.pin; tab.wanted = ""; tab.title = "" } else all.removeAt(at)
        if (!wasFront) return front
        active = 0
        return beside ?: others.firstOrNull { it.id == tab.opener }
            ?: (if (goesBack) others.maxByOrNull { it.used } else others.getOrNull(minOf(at, others.size - 1)))
    }

    private fun remember(tab: Tab) {
        val url = tab.url.ifEmpty { tab.wanted }
        if (tab.secret || !Address.isWeb(url)) return
        closed.add(Closed(url, tab.title))
        while (closed.size > 20) closed.removeAt(0)
    }

    fun setPinned(id: Int, on: Boolean) {
        val tab = find(id) ?: return
        if (on && (tab.secret || !Address.isWeb(tab.url))) return
        all.remove(tab)
        tab.pinned = on
        tab.pin = if (on) tab.url else ""
        all.add(all.count { it.pinned }, tab)
    }

    /** Tabs nobody looked at for so many hours; the ones closed. Pins and the tab in front stay. */
    fun expire(hours: Int, now: Long): List<Tab> {
        if (hours == 0) return emptyList()
        val beside = mate
        return all.filter { !it.pinned && it.id != active && it != beside && now - it.used > hours * 3_600_000L }.onEach { remember(it); untie(it.id); all.remove(it) }
    }

    /** Pins stay, the rest can still be reopened. */
    fun fresh() {
        for (tab in all.filter { !it.pinned }) { remember(tab); untie(tab.id); all.remove(tab) }
        active = 0
    }

    fun toJson(): String {
        val list = JSONArray()
        val kept = all.filter { !it.secret }
        for (t in kept) list.put(JSONObject().put("url", t.url).put("wanted", t.wanted).put("title", t.title).put("pinned", t.pinned).put("pin", t.pin).put("used", t.used).put("desktop", t.desktop))
        val gone = JSONArray()
        for (c in closed) gone.put(JSONObject().put("url", c.url).put("title", c.title))
        val open = front?.takeIf { !it.secret } ?: kept.maxByOrNull { it.used }
        val root = JSONObject().put("active", kept.indexOf(open)).put("tabs", list).put("closed", gone)
        val two = pair?.toList()?.map { id -> kept.indexOfFirst { it.id == id } }
        if (two != null && -1 !in two) root.put("pair", JSONArray(two)).put("ratio", ratio.toDouble())
        return root.toString()
    }

    companion object {
        fun fromJson(text: String): Tabs {
            val tabs = Tabs()
            val root = JSONObject(text)
            val list = root.getJSONArray("tabs")
            val active = root.optInt("active", -1)
            val ids = HashMap<Int, Int>()
            for (i in 0 until list.length()) {
                val o = list.optJSONObject(i) ?: continue
                val pin = o.optString("pin")
                val pinned = o.optBoolean("pinned") && Address.isWeb(pin)
                // Only web pages come back. A page another one had written is gone, and leaves nothing to show.
                val url = o.optString("url").takeIf(Address::isWeb) ?: if (pinned) pin else ""
                val tab = Tab(++tabs.last, url, if (url.isEmpty()) "" else Address.clean(o.optString("title")))
                tab.wanted = o.optString("wanted").takeIf(Address::isWeb).orEmpty()
                tab.pinned = pinned
                if (pinned) tab.pin = pin
                tab.used = o.optLong("used")
                tab.desktop = o.optBoolean("desktop")
                tabs.all.add(tab)
                ids[i] = tab.id
                if (i == active) tabs.active = tab.id
            }
            tabs.all.sortBy { !it.pinned }
            root.optJSONArray("pair")?.let { p -> if (tabs.split(ids[p.optInt(0, -1)] ?: 0, ids[p.optInt(1, -1)] ?: 0)) tabs.ratio = root.optDouble("ratio", 0.5).toFloat() }
            val gone = root.optJSONArray("closed") ?: JSONArray()
            for (i in 0 until gone.length()) gone.optJSONObject(i)?.let { if (Address.isWeb(it.optString("url"))) tabs.closed.add(Closed(it.getString("url"), it.optString("title"))) }
            return tabs
        }
    }
}
