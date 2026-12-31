package app.drift.browser

import android.app.AlertDialog
import android.text.InputType
import android.view.View
import android.widget.EditText
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.Switch
import org.json.JSONObject

/** The Settings screen, drawn from settings.json: the shared words, with the phone's own laid over them when Drift is built. */
class SettingsPanel(private val host: MainActivity) {
    private class Item(val id: String, val group: String, val title: String, val detail: String, val more: String)

    private val ui = host.ui
    private val prefs = host.prefs
    private val box = ui.column()
    private var query = ""
    private val groups: List<Pair<String, String>>
    private val items: List<Item>

    init {
        val all = JSONObject(host.assets.open("settings.json").bufferedReader().use { it.readText() })
        fun rows(part: String) = all.getJSONArray(part).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }
        groups = rows("groups").map { it.getString("id") to it.getString("title") }
        items = rows("items").map { Item(it.getString("id"), it.getString("group"), it.getString("title"), it.optString("detail"), it.optString("more")) }.filter { Fortress.fixed(it.id) == null && works(it) }
    }

    /** Never show one that does nothing on this phone. */
    private fun works(i: Item) = when (i.id) {
        "privacy.gpc", "privacy.clickIDs" -> Page.SCRIPTS
        "float.own" -> host.canFloat
        // What a site may use is not asked in Fortress: nothing.
        "privacy.forget" -> !Fortress.ON
        else -> i.id in Prefs.CONTROLS
    }

    fun show() {
        val field = EditText(host).apply {
            hint = "Find a setting"; textSize = 16f; inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS; setTextColor(ui.p.ink); setHintTextColor(ui.p.muted)
            background = ui.round(ui.p.ground, 14, ui.p.hairline); setPadding(ui.dp(18), 0, ui.dp(18), 0)
            addTextChangedListener(typed { query = it.trim().lowercase(); draw() })
        }
        val head = ui.row(ui.text("Settings", 22f, medium = true).apply { layoutParams = ui.rest() }, ui.icon(R.drawable.ic_close, "Close settings") { host.closePanel() })
        head.setPadding(ui.dp(20), ui.dp(8), ui.dp(6), ui.dp(4))
        box.setPadding(ui.dp(10), 0, ui.dp(10), ui.dp(24))
        draw()
        host.show("settings", ui.column(head).apply {
            setBackgroundColor(ui.p.frame)
            addView(field, ui.wide(height = ui.dp(48)).apply { setMargins(ui.dp(10), ui.dp(4), ui.dp(10), ui.dp(4)) })
            addView(ScrollView(host).apply { addView(box) }, ui.wide(1f, 0))
        })
    }

    private fun draw() {
        box.removeAllViews()
        val words = query.split(' ').filter { it.isNotEmpty() }
        for ((id, title) in groups) {
            val here = items.filter { i -> i.group == id && words.all { it in "$title ${i.title} ${i.detail} ${i.more}".lowercase() } }
            if (here.isEmpty()) continue
            box.addView(ui.text(title, 13f, ui.p.muted, medium = true).apply { setPadding(ui.dp(12), ui.dp(20), ui.dp(12), ui.dp(8)); isAccessibilityHeading = true })
            val card = ui.column().apply { background = ui.round(ui.p.ground, 14, ui.p.hairline); clipToOutline = true }
            here.forEachIndexed { n, i -> if (n > 0) card.addView(View(host).apply { setBackgroundColor(ui.p.hairline) }, ui.wide(height = ui.dp(1))); card.addView(row(i)) }
            box.addView(card, ui.wide())
        }
        if (box.childCount == 0) box.addView(ui.text("No setting has those words.", 16f, ui.p.muted, 0).apply { setPadding(ui.dp(12), ui.dp(24), ui.dp(12), 0) })
    }

    private fun row(i: Item): View {
        val words = ui.column(ui.text(i.title, 16f, lines = 0))
        listOf(detail(i), i.more).filter { it.isNotEmpty() }.forEach { words.addView(ui.text(it, 13.5f, ui.p.muted, 0).apply { setPadding(0, ui.dp(3), 0, 0) }) }
        val row = ui.row(words).apply { setPadding(ui.dp(16), ui.dp(12), ui.dp(16), ui.dp(12)); minimumHeight = ui.dp(56) }
        words.layoutParams = ui.rest().apply { marginEnd = ui.dp(12) }
        fun value(text: String, click: () -> Unit) { row.addView(ui.text(text, 14.5f, ui.p.ink, 2, true).apply { maxWidth = ui.dp(130) }); ui.touch(row, 0); row.accessibilityDelegate = ui.asButton; row.setOnClickListener { click() } }
        when (val c = Prefs.CONTROLS.getValue(i.id)) {
            is Prefs.Control.Switch -> {
                @Suppress("UseSwitchCompatOrMaterialCode")
                val s = Switch(host).apply { isChecked = prefs.on(c.key); contentDescription = i.title; setOnCheckedChangeListener { _, on -> set(c.key, on) } }
                row.addView(s, LinearLayout.LayoutParams(-2, ui.dp(48)))
                ui.touch(row, 0); row.setOnClickListener { s.toggle() }; row.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
            }
            is Prefs.Control.Choice -> value(c.all.firstOrNull { it.first.toString() == prefs[c.key].toString() }?.second ?: "") { choose(i.title, c.all, prefs[c.key]) { set(c.key, it); draw() } }
            is Prefs.Control.Button -> value(if (i.id == "general.default" && host.isDefault()) "Drift" else c.label) { press(i) }
            Prefs.Control.Special -> special(i, ::value)
        }
        return row
    }

    private fun detail(i: Item) = when {
        i.id == "updates.version" -> "${Fortress.NAME} ${BuildConfig.VERSION_NAME}, with WebView ${android.webkit.WebView.getCurrentWebViewPackage()?.versionName ?: "missing"}"
        i.id == "search.suggest" && Address.suggestEngine(prefs.text("search.engine"), prefs.text("search.customSuggest")) == null -> "Your own search engine has no suggestions address, so nothing is sent"
        else -> i.detail
    }

    private fun set(key: String, value: Any) { if (prefs.set(key, value)) host.apply(key) else host.say("That can't be used here") }

    private fun choose(title: String, all: List<Pair<Any, String>>, now: Any, done: (Any) -> Unit) = AlertDialog.Builder(host).setTitle(title)
        .setSingleChoiceItems(all.map { it.second }.toTypedArray(), all.indexOfFirst { it.first.toString() == now.toString() }) { d, n -> d.dismiss(); done(all[n].first) }
        .setNegativeButton("Cancel", null).show()

    private fun special(i: Item, value: (String, () -> Unit) -> Unit) = when (i.id) {
        "home.theme" -> {
            val now = Ui.WALLS.firstOrNull { prefs.text("home.theme") == "gradient" && it.of(prefs.text("home.tuning")) }?.name ?: "None"
            value(now) {
                choose(i.title, (listOf("None") + Ui.WALLS.map { it.name }).map { it to it }, now) { name ->
                    val wall = Ui.WALLS.firstOrNull { it.name == name }
                    if (wall != null) prefs.set("home.tuning", wall.tuning)
                    set("home.theme", if (wall == null) "off" else "gradient"); draw()
                }
            }
        }
        "search.engine" -> value(NAMES.getValue(prefs.text("search.engine"))) { choose(i.title, NAMES.toList(), prefs["search.engine"]) { if (it == "custom") custom() else { set("search.engine", it); draw() } } }
        else -> value(prefs.keywords().size.let { if (it == 0) "Add" else "$it" }) {
            write("Site shortcuts", "One a line: a word, a space, and an address with %s where the search goes.\n\nyt youtube.com/results?search_query=%s", listOf("" to prefs.keywords().joinToString("\n") { "${it.keyword} ${it.template}" }), true) { (text) ->
                val list = Prefs.readKeywords(text)
                if (list != null && prefs.set("search.keywords", list)) { draw(); true } else false
            }
        }
    }

    private fun custom() = write("Your own search engine", "An address with %s where the words go. The second one is only for suggestions, and must start with https.", listOf("Search address" to prefs.text("search.custom"), "Suggestions address (optional)" to prefs.text("search.customSuggest")), false) { (search, suggest) ->
        val good = Address.accepts(Address.written(search)) && (suggest.isBlank() || Address.suggestEngine("custom", suggest) != null)
        if (good) { prefs.set("search.custom", search.trim()); prefs.set("search.customSuggest", suggest.trim()); set("search.engine", "custom"); draw() }
        good
    }

    /** Asks for text. It stays open until `done` accepts what was written. */
    private fun write(title: String, text: String, fields: List<Pair<String, String>>, lines: Boolean, done: (List<String>) -> Boolean) {
        val inputs = fields.map { (hint, now) -> EditText(host).apply {
            this.hint = hint; setText(now)
            inputType = InputType.TYPE_CLASS_TEXT or if (lines) InputType.TYPE_TEXT_FLAG_MULTI_LINE or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS else InputType.TYPE_TEXT_VARIATION_URI
        } }
        val column = ui.column(*inputs.toTypedArray()).apply { setPadding(ui.dp(20), ui.dp(8), ui.dp(20), 0) }
        val dialog = AlertDialog.Builder(host).setTitle(title).setMessage(text).setView(column).setPositiveButton("Save", null).setNegativeButton("Cancel", null).show()
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setOnClickListener { if (done(inputs.map { it.text.toString() })) dialog.dismiss() else host.say("That isn't an address Drift can search with") }
    }

    private fun press(i: Item) {
        when (i.id) {
            "general.default" -> host.becomeDefault()
            "bookmarks.import" -> host.importMarks()
            "bookmarks.export" -> host.exportMarks()
            "privacy.forget" -> answers()
            "updates.version" -> AlertDialog.Builder(host).setTitle("Drift").setMessage(host.assets.open("notices.txt").bufferedReader().use { it.readText() }).setPositiveButton("Close", null).show()
            else -> host.clear(i.id)
        }
    }

    private fun answers() {
        val all = host.store.answers().filterValues { it.isNotEmpty() }.toList()
        if (all.isEmpty()) return host.say("No site has asked yet")
        val rows = all.map { (origin, what) -> origin + "\n" + what.entries.joinToString(", ") { (k, yes) -> "$k: " + if (yes) "allowed" else "refused" } }
        AlertDialog.Builder(host).setTitle("Tap a site to forget its answers").setItems(rows.toTypedArray()) { _, n -> host.store.forgetAnswers(all[n].first); host.say("${Address.host(all[n].first)} will have to ask again") }
            .setNeutralButton("Forget all") { _, _ -> host.store.forgetAnswers(null) }.setPositiveButton("Close", null).show()
    }

    private companion object {
        val NAMES = linkedMapOf("google" to "Google", "duckduckgo" to "DuckDuckGo", "bing" to "Bing", "ecosia" to "Ecosia", "startpage" to "Startpage", "kagi" to "Kagi", "brave" to "Brave", "qwant" to "Qwant", "custom" to "Your own")
    }
}
