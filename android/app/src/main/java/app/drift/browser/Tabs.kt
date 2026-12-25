package app.drift.browser

import org.json.JSONArray
import org.json.JSONObject

/** A tab as Drift knows it. `url` is only ever the address of a page that really arrived; empty for a blank tab. */
class Tab(val id: Int, var url: String = "", var title: String = "") {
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

    val front get() = all.firstOrNull { it.id == active }
    fun find(id: Int) = all.firstOrNull { it.id == id }

    fun add(place: String, url: String = "", title: String = "", now: Long): Tab {
        val tab = Tab(++last, url, title)
        tab.used = now
        val pins = all.count { it.pinned }
        val here = all.indexOfFirst { it.id == active }
        all.add(when (place) { "top" -> pins; "next" -> if (here < 0) all.size else maxOf(here + 1, pins); else -> all.size }, tab)
        return tab
    }

    fun activate(id: Int, now: Long): Boolean {
        front?.used = now
        val tab = find(id) ?: return false
        active = id
        tab.used = now
        return true
    }

    /** Closes a tab, or puts a pinned one's page away. Returns the tab to go to: null means a new blank one. */
    fun close(id: Int, goesBack: Boolean): Tab? {
        val at = all.indexOfFirst { it.id == id }
        if (at < 0) return front
        val tab = all[at]
        remember(tab)
        val wasFront = id == active
        val others = all.filter { it.id != id }
        if (tab.pinned) { tab.url = tab.pin; tab.wanted = ""; tab.title = "" } else all.removeAt(at)
        if (!wasFront) return front
        active = 0
        return others.firstOrNull { it.id == tab.opener }
            ?: (if (goesBack) others.maxByOrNull { it.used } else others.getOrNull(minOf(at, others.size - 1)))
    }

    private fun remember(tab: Tab) {
        val url = tab.url.ifEmpty { tab.wanted }
        if (!Address.isWeb(url)) return
        closed.add(Closed(url, tab.title))
        while (closed.size > 20) closed.removeAt(0)
    }

    fun setPinned(id: Int, on: Boolean) {
        val tab = find(id) ?: return
        if (on && !Address.isWeb(tab.url)) return
        all.remove(tab)
        tab.pinned = on
        tab.pin = if (on) tab.url else ""
        all.add(all.count { it.pinned }, tab)
    }

    /** Tabs nobody looked at for so many hours; the ones closed. Pins and the tab in front stay. */
    fun expire(hours: Int, now: Long): List<Tab> {
        if (hours == 0) return emptyList()
        return all.filter { !it.pinned && it.id != active && now - it.used > hours * 3_600_000L }.onEach { remember(it); all.remove(it) }
    }

    /** Pins stay, the rest can still be reopened. */
    fun fresh() {
        for (tab in all.filter { !it.pinned }) { remember(tab); all.remove(tab) }
        active = 0
    }

    fun toJson(): String {
        val list = JSONArray()
        for (t in all) list.put(JSONObject().put("url", t.url).put("wanted", t.wanted).put("title", t.title).put("pinned", t.pinned).put("pin", t.pin).put("used", t.used).put("desktop", t.desktop))
        val gone = JSONArray()
        for (c in closed) gone.put(JSONObject().put("url", c.url).put("title", c.title))
        return JSONObject().put("active", all.indexOfFirst { it.id == active }).put("tabs", list).put("closed", gone).toString()
    }

    companion object {
        fun fromJson(text: String): Tabs {
            val tabs = Tabs()
            val root = JSONObject(text)
            val list = root.getJSONArray("tabs")
            val active = root.optInt("active", -1)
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
                if (i == active) tabs.active = tab.id
            }
            tabs.all.sortBy { !it.pinned }
            val gone = root.optJSONArray("closed") ?: JSONArray()
            for (i in 0 until gone.length()) gone.optJSONObject(i)?.let { if (Address.isWeb(it.optString("url"))) tabs.closed.add(Closed(it.getString("url"), it.optString("title"))) }
            return tabs
        }
    }
}
