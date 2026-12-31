package app.drift.browser

import android.text.Editable
import android.text.InputType
import android.text.TextWatcher
import android.view.Gravity
import android.view.View
import android.view.ViewGroup
import android.view.inputmethod.EditorInfo
import android.widget.BaseAdapter
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.ListView
import android.widget.ScrollView

fun typed(run: (String) -> Unit) = object : TextWatcher {
    override fun beforeTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
    override fun onTextChanged(s: CharSequence?, a: Int, b: Int, c: Int) {}
    override fun afterTextChanged(s: Editable) = run(s.toString())
}

/** A list of rows made afresh each time. */
class Rows(private val list: () -> List<Any>, private val draw: (Any) -> View) : BaseAdapter() {
    private var now = list()
    fun again() { now = list(); notifyDataSetChanged() }
    override fun getCount() = now.size
    override fun getItem(i: Int) = now[i]
    override fun getItemId(i: Int) = i.toLong()
    override fun getView(i: Int, old: View?, parent: ViewGroup) = draw(now[i])
}

fun Ui.list(rows: Rows) = ListView(c).apply { adapter = rows; divider = null; selector = android.graphics.drawable.ColorDrawable(0); clipToPadding = false; setPadding(0, 0, 0, dp(16)) }

/** Two lines with a picture before them. */
fun Ui.entry(image: Int, title: String, sub: String, hosts: Boolean = false, click: () -> Unit): LinearLayout {
    val words = column(text(title, 16f))
    // A line with a host in it may lose its beginning, never its end.
    if (sub.isNotEmpty()) words.addView(text(sub, 13f, p.muted).apply { if (hosts) ellipsize = android.text.TextUtils.TruncateAt.START })
    val picture = ImageView(c).apply { setImageResource(image); imageTintList = android.content.res.ColorStateList.valueOf(p.muted); scaleType = ImageView.ScaleType.CENTER }
    return row().apply {
        addView(picture, LinearLayout.LayoutParams(dp(28), dp(28)))
        addView(words, rest().apply { marginStart = dp(12) })
        minimumHeight = dp(56); setPadding(dp(16), dp(6), dp(8), dp(6)); touch(this, 10); setOnClickListener { click() }
    }
}

/** The address field, over the whole screen; or one of the lists: "history", everywhere you have been, and "bookmarks". */
class AddressPanel(private val host: MainActivity, private val list: String = "") {
    private class Row(val image: Int, val title: String, val sub: String, val url: String = "", val go: () -> Unit)

    private val ui = host.ui
    private val history = list.isNotEmpty()
    private val here = if (history) "" else host.front?.url.orEmpty().takeIf(Address::isWeb).orEmpty()
    private var query = here
    private var found: Pair<String, List<String>> = "" to emptyList()
    private val rows: Rows = Rows(::offers) { draw(it as Row) }
    private val suggest: Suggest = Suggest { asked, words -> found = asked to words; rows.again() }

    private val field = EditText(host).apply {
        setText(here); textSize = 17f; isSingleLine = true; background = null; setTextColor(ui.p.ink); setHintTextColor(ui.p.muted)
        hint = if (history) "Find in $list" else "Search or enter address"
        inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_VARIATION_URI
        imeOptions = (if (history) EditorInfo.IME_ACTION_SEARCH else EditorInfo.IME_ACTION_GO) or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING or EditorInfo.IME_FLAG_NO_EXTRACT_UI
        setSelectAllOnFocus(true)
        addTextChangedListener(typed { changed(it) })
        setOnEditorActionListener { _, _, e -> if (e == null || e.action == android.view.KeyEvent.ACTION_DOWN) { if (!history) go(query) else host.keyboard(this, false) }; true }
    }

    fun show() {
        val top = ui.row(field, ui.icon(R.drawable.ic_close, "Close") { host.back() })
        field.layoutParams = LinearLayout.LayoutParams(0, ui.dp(52), 1f)
        top.setPadding(ui.dp(18), 0, ui.dp(2), 0)
        top.background = ui.round(ui.p.ground, 14, ui.p.hairline)
        val all = ui.column().apply {
            setBackgroundColor(ui.p.frame)
            addView(top, ui.wide().apply { setMargins(ui.dp(10), ui.dp(10), ui.dp(10), ui.dp(6)) })
            addView(ui.list(rows), ui.wide(1f, 0))
        }
        host.show("address", all)
        if (!history) host.keyboard(field, true)
    }

    private fun changed(now: String) {
        query = now
        rows.again()
        if (history) return
        suggest.cancel()
        if (!host.prefs.on("search.suggest") || host.front?.secret == true || now == here || !Address.sendable(now) || Address.keyword(now, host.prefs.keywords()) != null) return
        val engine = Address.suggestEngine(host.prefs.text("search.engine"), host.prefs.text("search.customSuggest")) ?: return
        suggest.ask(now, Address.search(engine, now))
    }

    private fun offers(): List<Row> {
        val places = { list: List<Store.Place> -> list.map { p -> Row(R.drawable.ic_history, p.title.ifEmpty { Address.tail(Address.host(p.url)) }, Address.brief(p.url), p.url) { host.open(p.url) } } }
        val marks = { all: List<Store.Mark> -> all.map { m -> Row(R.drawable.ic_mark, m.title.ifEmpty { Address.tail(Address.host(m.url)) }, Address.brief(m.url), m.url) { host.open(m.url) } } }
        if (list == "bookmarks") return marks(host.store.marks(query)).ifEmpty { listOf(Row(R.drawable.ic_mark, if (query.isBlank()) "No bookmarks yet" else "No bookmark has those words", "") {}) }
        if (history) return places(host.store.match(query, 500))
        if (query.isBlank() || query == here) return places(host.store.recent(8).filter { it.url != here })
        val q = query.trim().lowercase()
        val out = ArrayList<Row>()
        val url = Address.toUrl(query)
        Address.keyword(query, host.prefs.keywords())?.let { (k, words) -> out += Row(R.drawable.ic_search, words.ifEmpty { k.keyword }, "Search ${Address.host(Address.written(k.template))}") { go(query) } }
        if (out.isEmpty()) out += if (url != null) Row(R.drawable.ic_fill, Address.brief(url), "Open") { go(query) } else Row(R.drawable.ic_search, query.trim(), "Search ${Address.host(engine())}") { go(query) }
        host.tabs.all.filter { it.id != host.tabs.active && Address.isWeb(it.url) && (q in it.url.lowercase() || q in it.title.lowercase()) }.take(2)
            .forEach { t -> out += Row(R.drawable.ic_tab, t.title.ifEmpty { Address.tail(Address.host(t.url)) }, "Switch to tab \u00b7 ${Address.tail(Address.host(t.url))}") { host.closePanel(); host.activate(t.id) } }
        val kept = host.store.marks(query).take(3)
        out += marks(kept)
        out += places(host.store.match(query, 5).filter { p -> kept.none { it.url == p.url } })
        if (found.first == query) found.second.forEach { w -> out += Row(R.drawable.ic_search, w, "") { search(w) } }
        return out
    }

    private fun draw(r: Row) = ui.entry(r.image, r.title, r.sub) { suggest.cancel(); r.go() }.apply {
        if (r.url.isNotEmpty() && !history) addView(ui.icon(R.drawable.ic_fill, "Put in the field", ui.p.muted) { field.setText(r.url); field.setSelection(field.text.length) })
        if (history && r.url.isNotEmpty()) addView(ui.icon(R.drawable.ic_close, if (list == "history") "Forget ${r.title}" else "Remove ${r.title}", ui.p.muted) { if (list == "history") host.store.forget(r.url) else host.store.unmark(r.url); rows.again() })
    }

    private fun engine() = Address.engine(host.prefs.text("search.engine"), host.prefs.text("search.custom"))
    private fun search(words: String) = host.open(Address.search(engine(), words))

    private fun go(typed: String) {
        suggest.cancel()
        if (typed.isBlank()) return host.closePanel()
        val k = Address.keyword(typed, host.prefs.keywords())
        val url = Address.toUrl(typed)
        if (k != null) host.open(Address.search(Address.written(k.first.template), k.second)) else if (url != null) host.open(url) else search(typed)
    }
}

/** Every tab, pinned sites first. To `pick` one is to put it on screen beside the page in front. */
class TabsPanel(private val host: MainActivity, private val pick: Boolean = false) {
    private val ui = host.ui

    fun show() {
        val rows = Rows({ if (pick) host.tabs.all.filter { it.id != host.tabs.active } else host.tabs.all.toList() }) { draw(it as Tab) }
        val list = ui.list(rows)
        val head = ui.row(ui.text(if (pick) "Show beside this page" else "Tabs", 22f, medium = true).apply { layoutParams = ui.rest() }, ui.icon(R.drawable.ic_close, "Close the list") { host.closePanel() })
        head.setPadding(ui.dp(20), ui.dp(8), ui.dp(6), ui.dp(4))
        val foot = ui.row(if (pick) View(host).apply { layoutParams = LinearLayout.LayoutParams(0, 1) } else ui.button("Reopen closed") { host.reopen() }, View(host).apply { layoutParams = LinearLayout.LayoutParams(0, 1, 1f) }, ui.button("New tab", true) { if (pick) host.besideNew() else host.newTab() })
        foot.setPadding(ui.dp(14), ui.dp(8), ui.dp(14), ui.dp(10))
        val all = ui.column(head).apply { setBackgroundColor(ui.p.frame); addView(list, ui.wide(1f, 0)); addView(foot) }
        host.show(if (pick) "pick" else "tabs", all, { rows.again() })
        list.setSelection(maxOf(0, host.tabs.all.indexOf(host.front) - 3))
    }

    private fun draw(t: Tab): View {
        val site = Address.shown(t.url)
        val title = t.title.ifEmpty { Address.tail(site.name).ifEmpty { Address.host(t.wanted).let { if (it.isEmpty()) "New tab" else "Opening ${Address.tail(it)}\u2026" } } }
        val where = listOf(if (t.title.isEmpty()) "" else site.name, if (site.insecure) "Not secure" else "", if (t.pinned) "Pinned" else "", if (t.secret) "Private" else "", if (host.tabs.pair?.let { t.id == it.first || t.id == it.second } == true) "Split view" else "").filter { it.isNotEmpty() }.joinToString(" \u00b7 ")
        val row = ui.entry(if (t.pinned) R.drawable.ic_pin else R.drawable.ic_tab, title, where, true) { host.closePanel(); if (pick) host.beside(t.id) else host.activate(t.id) }
        host.icon(t)?.let { (row.getChildAt(0) as ImageView).run { imageTintList = null; scaleType = ImageView.ScaleType.FIT_CENTER; setPadding(ui.dp(4), ui.dp(4), ui.dp(4), ui.dp(4)); setImageBitmap(it) } }
        if (!pick) row.setOnLongClickListener { more(t, title); true }
        if (!pick) row.addView(ui.icon(R.drawable.ic_close, if (t.pinned) "Put $title away" else "Close $title", ui.p.muted) { host.closeTab(t.id) })
        if (t.id == host.tabs.active) { ui.touch(row, 12, ui.round(ui.p.ground, 12, ui.p.hairline)); row.isSelected = true; row.stateDescriptionCompat("In front") }
        return FrameLayout(host).apply { setPadding(ui.dp(8), ui.dp(2), ui.dp(8), ui.dp(2)); addView(row) }
    }

    private fun more(t: Tab, title: String) {
        val web = Address.isWeb(t.url)
        val rows = ArrayList<Pair<String, () -> Unit>>()
        if (t.pinned || web && !t.secret) rows += (if (t.pinned) "Unpin" else "Pin") to { pin(t) }
        if (t.id != host.tabs.active) rows += "Show beside this page" to { host.closePanel(); host.beside(t.id) }
        if (web) rows += (if (host.store.marked(t.url)) "Remove bookmark" else "Bookmark") to { host.bookmark(t) }
        if (web) rows += "Share" to { host.share(t.url) }
        if (host.tabs.all.any { it != t && !it.pinned }) rows += "Close the others" to { host.closeOthers(t.id) }
        android.app.AlertDialog.Builder(host).setTitle(title).setItems(rows.map { it.first }.toTypedArray()) { _, i -> rows[i].second() }.show()
    }

    private fun pin(t: Tab) { if (Address.isWeb(t.url) || t.pinned) { host.pin(t); host.say(if (t.pinned) "Pinned" else "No longer pinned") } }
}

fun View.stateDescriptionCompat(words: String) { if (android.os.Build.VERSION.SDK_INT >= 30) stateDescription = words }

/** What can be done with the page, from the bottom up. */
class MenuPanel(private val host: MainActivity) {
    private val ui = host.ui

    fun show() {
        val tab = host.front ?: return
        val page = host.page
        val web = page != null && Address.isWeb(tab.url)
        val box = ui.column()
        fun add(words: String, on: Boolean = true, click: () -> Unit) {
            if (!on) return
            box.addView(ui.text(words, 16f).apply {
                minHeight = ui.dp(48); setPadding(ui.dp(22), 0, ui.dp(22), 0); ui.touch(this, 0); accessibilityDelegate = ui.asButton
                setOnClickListener { host.closePanel(); click() }
            }, ui.wide())
        }
        fun rule() = box.addView(View(host).apply { setBackgroundColor(ui.p.hairline) }, ui.wide(height = ui.dp(1)).apply { setMargins(ui.dp(22), ui.dp(6), ui.dp(22), ui.dp(6)) })

        val quick = ui.row()
        fun quick(words: String, on: Boolean, click: () -> Unit) = quick.addView(ui.button(words) { host.closePanel(); click() }.apply { isEnabled = on; alpha = if (on) 1f else 0.4f; setPadding(ui.dp(4), 0, ui.dp(4), 0) }, LinearLayout.LayoutParams(0, ui.dp(48), 1f).apply { setMargins(ui.dp(4), 0, ui.dp(4), 0) })
        quick("Forward", page?.view?.canGoForward() == true) { page?.view?.goForward() }
        if (page != null && page.progress < 100) quick("Stop", true) { page.stop() } else quick("Reload", page != null) { page?.reload() }
        quick("Share", web) { host.share(tab.url) }
        quick.setPadding(ui.dp(14), ui.dp(14), ui.dp(14), ui.dp(8))
        box.addView(quick)

        if (Fortress.ON && web) add(if (Fortress.trusts(Address.host(tab.url))) "Block scripts on this site" else "Allow scripts on this site") { host.turnScripts() }
        add("New tab") { host.newTab() }
        add("New private tab", Drift.canHide) { host.newTab(true) }
        add("Close all private tabs", !Fortress.ON && host.tabs.all.any { it.secret }) { host.closeSecrets() }
        add("Reopen closed tab", host.tabs.closed.isNotEmpty()) { host.reopen() }
        add(if (tab.pinned) "Unpin this site" else "Pin this site", web && !tab.secret || tab.pinned) { host.pin(tab) }
        rule()
        if (host.tabs.mate == null) add("Split view") { host.chooseBeside() } else {
            add("Swap the two pages") { host.swap() }
            add("Leave split view") { host.unsplit() }
        }
        if (web) {
            rule()
            add(if (host.store.marked(tab.url)) "Remove bookmark" else "Bookmark this page") { host.bookmark(tab) }
            add("Find in page") { host.find() }
            add(if (page.reading) "Leave reading mode" else "Reading mode") { host.read() }
            add(if (tab.desktop) "Request phone site" else "Request desktop site") { host.desktop() }
            add("Print or save as PDF") { host.print() }
            add("Add to home screen", host.canPlace) { host.place() }
            add("Hide something", !tab.secret) { host.hide() }
            val n = host.hiddenHere()
            add("Bring back what you hid ($n)", n > 0 && !tab.secret) { host.unhide() }
            val size = ui.text(Prefs.percent(host.zoom(0)), 15f, ui.p.muted).apply { gravity = Gravity.CENTER; layoutParams = LinearLayout.LayoutParams(ui.dp(56), ui.dp(48)) }
            fun step(words: String, says: String, by: Int) = ui.button(words) { size.text = Prefs.percent(host.zoom(by)) }.apply { contentDescription = says; layoutParams = LinearLayout.LayoutParams(ui.dp(56), ui.dp(48)); setPadding(0, 0, 0, 0) }
            if (!tab.secret) box.addView(ui.row(ui.text("Text size", 16f).apply { layoutParams = ui.rest() }, step("A\u2212", "Smaller text", -1), size, step("A+", "Larger text", 1)).apply { setPadding(ui.dp(22), ui.dp(2), ui.dp(16), ui.dp(2)) })
        }
        rule()
        add("Bookmarks") { AddressPanel(host, "bookmarks").show() }
        add("History") { AddressPanel(host, "history").show() }
        add("Downloads") { host.showDownloads() }
        add("Settings") { SettingsPanel(host).show() }
        add("Close and forget everything", Fortress.ON) { host.finishAndRemoveTask() }

        val sheet = ScrollView(host).apply { background = ui.round(ui.p.ground, 18); clipToOutline = true; addView(box); setPadding(0, 0, 0, ui.dp(10)); isClickable = true }
        val shade = FrameLayout(host).apply {
            setBackgroundColor(0x40000000)
            addView(sheet, FrameLayout.LayoutParams(minOf(ui.dp(480), host.resources.displayMetrics.widthPixels - ui.dp(16)), -2, Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply { setMargins(ui.dp(8), ui.dp(24), ui.dp(8), ui.dp(8)) })
            setOnClickListener { host.closePanel() }
        }
        host.show("menu", shade)
    }
}
