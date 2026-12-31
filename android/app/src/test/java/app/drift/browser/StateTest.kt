package app.drift.browser

import org.json.JSONArray
import org.json.JSONObject
import org.junit.Assert.*
import org.junit.Assume.assumeFalse
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class StateTest {
    @get:Rule val temp = TemporaryFolder()

    // ---------- Files ----------

    @Test fun anUnreadableFileIsKept() {
        val file = File(temp.root, "settings.json")
        repeat(2) {
            file.writeText("{oops$it")
            val disk = Disk(temp.root)
            assertEquals("system", Prefs(disk).also { p -> p.set("look", "dark"); p.set("look", "system") }.text("look"))
            disk.flush()
        }
        assertEquals("{oops0", File(temp.root, "settings.json.unreadable").readText())
        assertEquals("{oops1", File(temp.root, "settings.json.unreadable2").readText())
    }

    @Test fun savedAndReadBack() {
        assumeFalse(Fortress.ON)
        File(temp.root, "settings.json").writeText("""{"look":"pink","start.fresh":true,"stranger":1}""")
        val disk = Disk(temp.root)
        val p = Prefs(disk)
        assertEquals("system", p.text("look"))
        assertTrue(p.on("start.fresh"))
        p.set("pageZoom", 1.25)
        p.set("start.fresh", false)
        disk.flush()
        assertEquals(listOf("pageZoom"), JSONObject(File(temp.root, "settings.json").readText()).keys().asSequence().toList())
        assertEquals(1.25, Prefs(Disk(temp.root)).num("pageZoom"), 0.0)
        assertFalse(File(temp.root, "settings.json.tmp").exists())
    }

    @Test fun theLastOfManySavesWins() {
        val disk = Disk(temp.root)
        for (i in 1..50) disk.save("x", 0) { "$i" }
        disk.flush()
        assertEquals("50", File(temp.root, "x").readText())
    }

    // ---------- Settings ----------

    @Test fun defaultsPassTheirOwnChecks() { for ((key, row) in Prefs.TABLE) assertTrue(key, row.first.ok(row.second)) }

    @Test fun valuesAreChecked() {
        val p = Prefs(Disk(temp.root))
        assertTrue(p.set("look", "dark"))
        for ((key, bad) in listOf("look" to "pink", "look" to 1, "tabs.close.after" to 13, "pageZoom" to 99.0, "nope" to true, "home.tuning" to "[1]", "search.custom" to "a\nb",
            "search.keywords" to JSONArray("""[{"keyword":"a b","template":"https://a.com/%s"}]"""), "search.keywords" to JSONArray("[3]"))) assertFalse(key, p.set(key, bad))
        assertNull(Prefs.readKeywords("yt https://%s.com/"))
        assertTrue(p.set("search.keywords", Prefs.readKeywords("yt youtube.com/results?search_query=%s\n\nw  en.wikipedia.org/wiki/%s")!!))
        assertEquals(listOf("yt", "w"), p.keywords().map { it.keyword })
    }

    private fun rows(all: JSONObject, part: String) = all.getJSONArray(part).let { a -> (0 until a.length()).map { a.getJSONObject(it) } }

    @Test fun everySettingShownHasAControlAndTrueWords() {
        val all = JSONObject(File(System.getProperty("drift.settings")!!).readText())
        val items = rows(all, "items")
        val groups = rows(all, "groups").map { it.getString("id") }
        assertEquals(Prefs.CONTROLS.keys, items.map { it.getString("id") }.toSet())
        val words = Regex("Ctrl|Windows'|Shift\\+|\\bPC\\b|\\bMac\\b|right-click|pointer|window's|searchbrowser", RegexOption.IGNORE_CASE)
        for (i in items) {
            assertTrue(i.getString("group"), i.getString("group") in groups)
            assertFalse(i.toString(), words.containsMatchIn(i.toString()))
        }
        for (c in Prefs.CONTROLS.values) when (c) {
            is Prefs.Control.Switch -> assertTrue(c.key, Prefs.TABLE.getValue(c.key).second is Boolean)
            is Prefs.Control.Choice -> for ((v, _) in c.all) assertTrue(c.key, Prefs.TABLE.getValue(c.key).first.ok(v))
            else -> {}
        }
    }

    // ---------- Tabs ----------

    private fun Tabs.open(url: String, place: String = "end", now: Long = 0) = add(place, url, "", now).also { activate(it.id, now) }
    private fun Tabs.row() = all.joinToString(" ") { it.url.removePrefix("https://").removeSuffix(".com") }

    @Test fun tabsKeepTheirPlaces() {
        assumeFalse(Fortress.ON)
        val t = Tabs()
        val a = t.open("https://a.com"); t.open("https://b.com"); t.activate(a.id, 1)
        t.open("https://c.com", "next"); t.open("https://d.com", "top")
        assertEquals("d a c b", t.row())
        t.setPinned(t.all.last().id, true)
        assertEquals("b d a c", t.row())
        t.open("https://e.com", "top")
        assertEquals("b e d a c", t.row())
    }

    @Test fun closingGoesToTheRightTab() {
        assumeFalse(Fortress.ON)
        val t = Tabs()
        val a = t.open("https://a.com", now = 1); val b = t.open("https://b.com", now = 2); val c = t.open("https://c.com", now = 3)
        t.activate(a.id, 4); t.activate(c.id, 5); t.activate(b.id, 6)
        assertEquals(c, t.close(b.id, true))
        t.activate(c.id, 7)
        val popup = t.open("https://p.com", now = 8); popup.opener = a.id
        assertEquals(a, t.close(popup.id, false))
        t.activate(a.id, 9)
        assertEquals(c, t.close(a.id, false))
        t.activate(c.id, 10)
        assertNull(t.close(c.id, false))
        assertEquals(listOf("b", "p", "a", "c"), t.closed.map { Address.host(it.url).removeSuffix(".com") })
    }

    @Test fun aPinIsPutAwayNotClosed() {
        assumeFalse(Fortress.ON)
        val t = Tabs()
        val a = t.open("https://a.com"); t.setPinned(a.id, true)
        a.url = "https://a.com/deep"
        assertNull(t.close(a.id, false))
        assertEquals("https://a.com", t.all.single().url)
    }

    @Test fun tabsComeBack() {
        assumeFalse(Fortress.ON)
        val t = Tabs()
        t.open("https://a.com"); val b = t.open("https://b.com"); t.open("about:blank")
        t.setPinned(b.id, true); t.activate(b.id, 5)
        val back = Tabs.fromJson(t.toJson())
        assertEquals("b a ", back.row())
        assertEquals("https://b.com", back.front!!.url)
        assertEquals("", Tabs.fromJson("""{"tabs":[{"url":"javascript:1","title":"Bank"},7]}""").all.single().let { it.url + it.title })
        assertThrows(Exception::class.java) { Tabs.fromJson("nonsense") }
    }

    @Test fun oldTabsClose() {
        assumeFalse(Fortress.ON)
        val t = Tabs(); val hour = 3_600_000L
        t.open("https://a.com"); val p = t.open("https://p.com"); t.setPinned(p.id, true)
        t.open("https://new.com", now = 20 * hour); t.open("https://front.com", now = 20 * hour)
        assertEquals(0, t.expire(0, 900 * hour).size)
        assertEquals(1, t.expire(12, 25 * hour).size)
        assertEquals("p new front", t.row())
        t.fresh()
        assertEquals("p", t.row())
    }

    @Test fun twoTabsShareTheScreen() {
        assumeFalse(Fortress.ON)
        val t = Tabs()
        val a = t.open("https://a.com"); val b = t.open("https://b.com"); val c = t.open("https://c.com")
        assertFalse(t.split(c.id, c.id) || t.split(c.id, 99))
        assertTrue(t.split(c.id, a.id)); t.ratio = 0.95f
        assertEquals(a, t.mate); assertEquals(0.8f, t.ratio, 0f)
        t.activate(a.id, 1); assertEquals(c, t.mate)
        t.swap(); assertEquals(a.id to c.id, t.pair); assertEquals(0.2f, t.ratio, 0.001f)
        val back = Tabs.fromJson(t.toJson())
        assertEquals("https://c.com", back.mate!!.url); assertEquals(0.2f, back.ratio, 0.001f)
        assertEquals(b, t.beyond(1)); t.activate(b.id, 2); assertNull(t.mate); assertEquals(c, t.beyond(1)); assertEquals(a, t.beyond(-1))
        t.activate(a.id, 3); t.activate(b.id, 9); assertEquals(9, c.used); t.activate(a.id, 10)
        assertEquals(c, t.close(a.id, false)); assertNull(t.pair)
        assertNull(Tabs.fromJson("""{"tabs":[{"url":"https://a.com"}],"active":0,"pair":[0,7]}""").pair)
    }

    @Test fun fortressKeepsNoTabs() {
        assumeTrue(Fortress.ON)
        val t = Tabs(); t.open("https://a.com"); t.open("https://b.com")
        assertFalse("https" in t.toJson())
        t.close(t.all.last().id, false)
        assertEquals(0, t.closed.size)
    }

    @Test fun privateTabsAreNotWrittenDown() {
        assumeFalse(Fortress.ON)
        val t = Tabs()
        t.open("https://a.com", now = 1); val s = t.add("end", "https://secret.com", "Secret", 2, true); t.activate(s.id, 2)
        t.split(s.id, t.all.first().id); t.setPinned(s.id, true)
        assertFalse("secret" in t.toJson().lowercase())
        assertEquals("https://a.com", Tabs.fromJson(t.toJson()).front!!.url)
        t.close(s.id, false)
        assertEquals(0, t.closed.size)
    }

    // ---------- History and sites ----------

    @Test fun bookmarksGoOutAndComeBack() {
        val disk = Disk(temp.root); val s = Store(disk)
        s.mark("https://a.com/?x=1&y=\"2\"", "A <b> & \"c\""); s.mark("javascript:1", "no"); s.mark("https://b.com", "Bee")
        val file = s.exportMarks()
        s.unmark("https://b.com"); assertEquals(1, s.marks().size)
        assertEquals(1, s.importMarks(file)); assertEquals(0, s.importMarks(file))
        assertEquals(1, s.importMarks("<DT><a add_date=\"1\" HREF=\"https://c.com/\" ICON=\"data:x\">See</A><A HREF=\"javascript:alert(1)\">bad</A>"))
        assertEquals("Bee", s.marks("bee").single().title)
        disk.flush()
        val again = Store(Disk(temp.root))
        assertEquals("A <b> & \"c\"", again.marks("a.com").single().title); assertTrue(again.marked("https://c.com/"))
    }

    @Test fun historyFindsPlaces() {
        val disk = Disk(temp.root); val s = Store(disk)
        s.visit("https://www.example.com/", 1); s.visit("https://news.com/example", 2); s.visit("https://news.com/example", 3); s.visit("about:blank", 4)
        s.title("https://www.example.com/", "Hello there")
        assertEquals(listOf("https://www.example.com/", "https://news.com/example"), s.match("exam", 9).map { it.url })
        assertEquals("https://www.example.com/", s.match("there hello", 9).single().url)
        assertEquals("https://news.com/example", s.recent(1).single().url)
        disk.flush()
        assertEquals(2, Store(Disk(temp.root)).recent(9).size)
        s.clearHistory(); disk.flush()
        assertEquals(0, Store(Disk(temp.root)).recent(9).size)
    }

    @Test fun sitesAreRemembered() {
        val disk = Disk(temp.root); var s = Store(disk)
        s.hide("https://a.com", "#x"); s.hide("https://a.com", "#x"); s.zoom("a.com", 1.5); s.allow("https://a.com", "camera", false)
        disk.flush(); s = Store(Disk(temp.root))
        assertEquals(mapOf("https://a.com" to listOf("#x")), s.hidden())
        assertEquals(1.5, s.zoom("a.com")!!, 0.0)
        assertNull(s.zoom("b.com"))
        assertEquals(false, s.allowed("https://a.com", "camera"))
        assertNull(s.allowed("https://b.com", "camera"))
        s.unhide("https://a.com"); s.forgetAnswers(null)
        assertTrue(s.hidden().isEmpty() && s.answers().isEmpty())
    }

    // ---------- Blocking and links ----------

    @Test fun blocking() {
        val b = Blocker(File(System.getProperty("drift.assets"), "blocked.txt").readText())
        assertTrue(b.blocks("https://securepubads.g.doubleclick.net/x", "news.com"))
        assertFalse(b.blocks("https://notdoubleclick.net/x", "news.com"))
        assertFalse(b.blocks("https://news.com/doubleclick.net", "news.com"))
        assertFalse(b.blocks("https://static.hotjar.com/x", "www.hotjar.com"))
        assertFalse(b.blocks("https://www.google.com/", "a.com"))
        for (d in b.domains) assertEquals("https://$d", Address.toUrl(d))
    }

    @Test fun whereLinksMayGo() {
        fun step(url: String, main: Boolean = true, tapped: Boolean = true, front: Boolean = true) = Step.of(url, main, tapped, front)
        assertEquals(Step.LOAD, step("https://a.com/", tapped = false))
        assertEquals(Step.LOAD, step("about:blank"))
        for (no in listOf("file:///sdcard/x", "content://x/y", "javascript:alert(1)", "data:text/html,x", "blob:https://a.com/1", "android-app://x", "chrome://crash", "FILE:///x", "nonsense", "about:srcdoc")) assertEquals(no, Step.REFUSE, step(no))
        for (ask in listOf("tel:123", "mailto:a@b.c", "intent://x#Intent;end", "market://details?id=x")) {
            assertEquals(Step.ASK, step(ask))
            assertEquals(Step.REFUSE, step(ask, tapped = false))
            assertEquals(Step.REFUSE, step(ask, front = false))
        }
        assertEquals(Step.LOAD, step("about:srcdoc", main = false))
        assertTrue(Step.mayLeave("tel") && !Step.mayLeave("CONTENT") && !Step.mayLeave("file"))
    }
}
