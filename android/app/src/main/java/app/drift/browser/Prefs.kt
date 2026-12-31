package app.drift.browser

import app.drift.browser.Address.Keyword
import org.json.JSONArray
import org.json.JSONObject

/** Settings: defaults, and checks on every value that comes in. Keys and values are those of src/prefs.rs. */
class Prefs(private val disk: Disk) {
    sealed class Kind(val ok: (Any) -> Boolean) {
        object Bool : Kind({ it is Boolean })
        class Num(range: ClosedFloatingPointRange<Double>) : Kind({ it is Number && it.toDouble() in range })
        class Ints(all: List<Int>) : Kind({ (it is Int || it is Long) && (it as Number).toInt() in all })
        class One(all: List<String>) : Kind({ it in all })
        object Text : Kind({ it is String && it.length <= 2000 && it.none(Char::isISOControl) })
        object Keywords : Kind({ it is JSONArray && it.length() <= 200 && keywords(it).let { l -> l.size == it.length() && l.all(Address::acceptsKeyword) } })
        object Tuning : Kind({ it is String && it.length <= 1000 && try { JSONObject(it); true } catch (_: Exception) { false } })
    }

    /** How a setting is changed on the Settings screen. */
    sealed class Control {
        class Switch(val key: String) : Control()
        class Choice(val key: String, val all: List<Pair<Any, String>>) : Control()
        /** Drawn and handled by the Settings screen itself. */
        object Special : Control()
        class Button(val label: String) : Control()
    }

    /** Only what differs from the default, so a better default still reaches everyone who never changed it. */
    private val changed: JSONObject = disk.load(FILE) { text ->
        val all = JSONObject(text)
        JSONObject().also { good -> for (key in all.keys()) if (TABLE[key]?.first?.ok?.invoke(all.get(key)) == true) good.put(key, all.get(key)) }
    } ?: JSONObject()

    operator fun get(key: String): Any = Fortress.fixed(key) ?: changed.opt(key) ?: TABLE.getValue(key).second
    fun on(key: String) = get(key) == true
    fun text(key: String) = get(key).toString()
    fun num(key: String) = (get(key) as Number).toDouble()
    fun keywords() = keywords(get("search.keywords") as JSONArray)

    /** Whether the value is one this setting can have. */
    fun set(key: String, value: Any): Boolean {
        val (kind, default) = TABLE[key] ?: return false
        if (!kind.ok(value) || Fortress.fixed(key) != null) return false
        if (value.toString() == default.toString()) changed.remove(key) else changed.put(key, value)
        val text = changed.toString(2)
        disk.save(FILE) { text }
        return true
    }

    companion object {
        const val FILE = "settings.json"
        val ZOOMS = listOf(0.5, 0.75, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0)

        val TABLE: Map<String, Pair<Kind, Any>> = mapOf(
            "look" to (Kind.One(listOf("light", "dark", "system")) to "system"),
            "layout.cards" to (Kind.Bool to true),
            // On here and off on Windows: a phone has no tab in sight whose ring could say a page is loading.
            "fold.loadingLine" to (Kind.Bool to true),
            "motion.instant" to (Kind.Bool to false),
            "home.theme" to (Kind.One(listOf("off", "solid", "gradient")) to "off"),
            "home.tuning" to (Kind.Tuning to "{}"),
            "tabs.newPlace" to (Kind.One(listOf("next", "top", "end")) to "next"),
            "tabs.closeGoesBack" to (Kind.Bool to false),
            "tabs.close.after" to (Kind.Ints(listOf(0, 12, 24, 168, 720)) to 0),
            "search.engine" to (Kind.One(Address.ENGINES) to if (Fortress.ON) "duckduckgo" else "google"),
            "search.custom" to (Kind.Text to ""),
            "search.customSuggest" to (Kind.Text to ""),
            "search.suggest" to (Kind.Bool to false),
            "search.keywords" to (Kind.Keywords to JSONArray()),
            "float.away" to (Kind.Bool to false),
            "pageZoom" to (Kind.Num(0.5..3.0) to 1.0),
            "start.fresh" to (Kind.Bool to false),
            "shield" to (Kind.Bool to true),
            "sites.keep" to (Kind.Bool to true),
            "privacy.clickIDs" to (Kind.Bool to true),
            "privacy.gpc" to (Kind.Bool to true),
            "privacy.httpsFirst" to (Kind.Bool to true),
        )

        /** Every setting of settings-android.json. A test keeps the two alike. */
        val CONTROLS: Map<String, Control> = mapOf(
            "general.default" to Control.Button("Choose"),
            "bookmarks.import" to Control.Button("Choose a file"),
            "bookmarks.export" to Control.Button("Save"),
            "look" to Control.Choice("look", listOf("system" to "System", "light" to "Light", "dark" to "Dark")),
            "layout.cards" to Control.Switch("layout.cards"),
            "fold.loadingLine" to Control.Switch("fold.loadingLine"),
            "motion.instant" to Control.Switch("motion.instant"),
            "home.theme" to Control.Special,
            "tabs.newPlace" to Control.Choice("tabs.newPlace", listOf("next" to "After current", "top" to "Top", "end" to "End")),
            "tabs.closeGoesBack" to Control.Switch("tabs.closeGoesBack"),
            "tabs.close.after" to Control.Choice("tabs.close.after", listOf(0 to "Never", 12 to "After 12 hours", 24 to "After a day", 168 to "After a week", 720 to "After 30 days")),
            "search.engine" to Control.Special,
            "search.suggest" to Control.Switch("search.suggest"),
            "search.keywords" to Control.Special,
            "float.own" to Control.Switch("float.away"),
            "pageZoom" to Control.Choice("pageZoom", ZOOMS.map { it to percent(it) }),
            "start.fresh" to Control.Choice("start.fresh", listOf(false to "Last time's tabs", true to "A new tab")),
            "shield" to Control.Switch("shield"),
            "sites.keep" to Control.Switch("sites.keep"),
            "privacy.clickIDs" to Control.Switch("privacy.clickIDs"),
            "privacy.gpc" to Control.Switch("privacy.gpc"),
            "privacy.httpsFirst" to Control.Switch("privacy.httpsFirst"),
            "privacy.forget" to Control.Button("See"),
            "clear.history" to Control.Button("Clear"),
            "clear.cookies" to Control.Button("Clear"),
            "clear.cache" to Control.Button("Clear"),
            "updates.version" to Control.Button("Notices"),
        )

        fun percent(zoom: Double) = "${Math.round(zoom * 100)}%"

        fun keywords(list: JSONArray): List<Keyword> = (0 until list.length()).mapNotNull { i ->
            val k = list.optJSONObject(i) ?: return@mapNotNull null
            Keyword(k.optString("keyword"), k.optString("template"))
        }

        /** Site shortcuts as they are typed, one a line: "yt youtube.com/results?search_query=%s". Null when a line isn't one. */
        fun readKeywords(text: String): JSONArray? {
            val out = JSONArray()
            for (line in text.lines().map(String::trim).filter(String::isNotEmpty)) {
                val parts = line.split(Regex("\\s+"), 2)
                val k = Keyword(parts[0], parts.getOrElse(1) { "" })
                if (!Address.acceptsKeyword(k)) return null
                out.put(JSONObject().put("keyword", k.keyword).put("template", k.template))
            }
            return out
        }
    }
}
