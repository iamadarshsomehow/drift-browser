package app.drift.browser

import android.annotation.SuppressLint
import android.app.Activity
import android.app.DownloadManager
import android.app.PictureInPictureParams
import android.app.UiModeManager
import android.app.role.RoleManager
import android.content.ActivityNotFoundException
import android.content.ComponentCallbacks2
import android.content.Context
import android.content.Intent
import android.content.pm.ActivityInfo
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Insets
import android.graphics.Outline
import android.net.Uri
import android.os.Build.VERSION.SDK_INT
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.Looper
import android.util.Rational
import android.view.Gravity
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.View
import android.view.ViewGroup
import android.view.ViewOutlineProvider
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputMethodManager
import android.webkit.CookieManager
import android.webkit.URLUtil
import android.webkit.ValueCallback
import android.webkit.WebChromeClient
import android.widget.EditText
import android.widget.FrameLayout
import android.widget.ImageView
import android.widget.LinearLayout
import android.widget.TextView
import android.widget.Toast

/** The window: the page's card, the pill under it, and everything the pages ask of Drift. */
class MainActivity : Activity() {
    lateinit var disk: Disk; private set
    lateinit var prefs: Prefs; private set
    lateinit var store: Store; private set
    lateinit var tabs: Tabs; private set
    lateinit var ui: Ui; private set
    lateinit var asks: Asks; private set

    private val pages = HashMap<Int, Page>()
    /** What a page put away to save memory needs to come back with its past. */
    private val resting = HashMap<Int, Bundle>()
    private val crashes = HashMap<Int, Long>()
    private val stuck = HashSet<Int>()
    private val main = Handler(Looper.getMainLooper())

    private lateinit var root: FrameLayout
    private lateinit var card: FrameLayout
    private lateinit var deck: Deck
    /** What lies over the page in front, and over it alone. */
    private lateinit var top: FrameLayout
    /** Stands in for the page beside, while that has nothing to show. */
    private lateinit var beyond: TextView
    private lateinit var over: FrameLayout
    private lateinit var line: View
    private lateinit var bar: LinearLayout
    private lateinit var pill: LinearLayout
    private lateinit var warn: TextView
    private lateinit var veil: TextView
    private lateinit var name: TextView
    private lateinit var soon: TextView
    private lateinit var count: TextView
    private lateinit var backButton: ImageView
    private lateinit var foot: FrameLayout
    private var overKind = ""
    private var typing = false

    var panel: View? = null; private set
    private var panelBack: (() -> Unit)? = null
    private var tool: View? = null
    private var toolEnd: (() -> Unit)? = null
    private var found: ((Int, Int) -> Unit)? = null

    private var full: View? = null
    private var fullPage: Page? = null
    private var fullDone: WebChromeClient.CustomViewCallback? = null
    private var files: ValueCallback<Array<Uri>>? = null

    val front get() = tabs.front
    val page get() = pages[tabs.active]
    /** The pages on screen: the one in front, and the one beside it. */
    private var awake = emptyList<Page>()
    /** Lets the pages on screen run, and those that were there before rest. */
    private fun rouse() {
        val now = shown()
        awake.filter { it !in now && pages[it.tab.id] === it }.forEach { it.view.onPause() }
        now.forEach { it.view.onResume() }
        awake = now
    }
    private fun shown() = listOfNotNull(page, tabs.mate?.let { pages[it.id] })
    fun isFront(p: Page) = pages[tabs.active] === p && !isStopped
    private var isStopped = true
    /** The phone has no web engine; only a message is on screen. */
    private var dead = false
    /** The web engine is loaded. It takes most of Drift's memory, so nothing may touch it before a page needs it. */
    private var running = false

    // ---------- Starting and stopping ----------

    override fun attachBaseContext(base: Context) {
        super.attachBaseContext(base)
        if (Fortress.ON) {
            // Sites are told the phone's language. Fortress speaks English, so that says nothing.
            android.os.LocaleList.setDefault(android.os.LocaleList(java.util.Locale.US))
            java.util.TimeZone.setDefault(java.util.TimeZone.getTimeZone("UTC"))
        }
        disk = Disk(java.io.File(base.filesDir, "drift"))
        prefs = Prefs(disk)
        // From Android 12 the phone itself keeps the app's look (see applyLook).
        if (SDK_INT < 31 && prefs.text("look") != "system") applyOverrideConfiguration(Configuration().apply {
            uiMode = if (prefs.text("look") == "dark") Configuration.UI_MODE_NIGHT_YES else Configuration.UI_MODE_NIGHT_NO
        })
    }

    override fun onCreate(state: Bundle?) {
        super.onCreate(state)
        store = Store(disk)
        asks = Asks(this)
        Drift.blocker = Blocker(assets.open("blocked.txt").bufferedReader().use { it.readText() })
        Drift.blocking = prefs.on("shield")
        tabs = disk.load("session.json", Tabs::fromJson) ?: Tabs()
        // Coming back after Android ended the app is no new start.
        if (state == null && prefs.on("start.fresh")) tabs.fresh()
        if (SDK_INT >= 30) window.setDecorFitsSystemWindows(false)
        if (SDK_INT >= 33) onBackInvokedDispatcher.registerOnBackInvokedCallback(0) { back() }
        build()
        // Only asks which engine the phone has. Loading it waits for the first page.
        if (android.webkit.WebView.getCurrentWebViewPackage() == null) return noEngine()
        val asked = if (state == null) visitor(intent) else null
        if (asked != null) openVisitor(asked) else activate(front?.id ?: tabs.all.firstOrNull { !it.pinned }?.id ?: blank().id)
    }

    private fun noEngine() {
        dead = true
        setContentView(ui.text("Drift needs Android System WebView, which is missing or switched off on this phone.", 18f, lines = 0).apply { gravity = Gravity.CENTER; setPadding(ui.dp(32), 0, ui.dp(32), 0) })
    }

    private fun visitor(i: Intent?) = i?.takeIf { it.action == Intent.ACTION_VIEW && it.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0 }?.dataString?.takeIf(Address::isWeb)

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        if (dead) return
        visitor(intent)?.let(::openVisitor)
    }

    private fun openVisitor(url: String) {
        closePanel()
        val tab = front?.takeIf(::untouched) ?: blank()
        tab.visitor = true
        activate(tab.id)
        open(url)
    }

    override fun onStart() {
        super.onStart()
        if (dead) return
        isStopped = false
        for (t in tabs.expire((prefs["tabs.close.after"] as Number).toInt(), now())) drop(t.id)
        forget()
        rouse()
        changed()
    }

    override fun onStop() {
        super.onStop()
        isStopped = true
        if (dead) return
        // Also how the small video window closes.
        if (full != null) leaveFullScreen()
        shown().forEach { it.view.onPause() }
        front?.used = now()
        tabs.mate?.used = now()
        if (running && !Fortress.ON) CookieManager.getInstance().flush()
        saveTabs()
        disk.flush()
    }

    override fun onDestroy() {
        asks.close()
        pages.values.forEach { it.close() }
        pages.clear()
        if (!dead) Drift.forget()
        super.onDestroy()
        if (Fortress.ON && isFinishing) {
            // The engine keeps things in memory and writes them down when it likes. Without the program there is nothing left to do so.
            disk.flush()
            Drift.wipe(this, true)
            android.os.Process.killProcess(android.os.Process.myPid())
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (!dead && level >= ComponentCallbacks2.TRIM_MEMORY_BACKGROUND) rest(1)
    }

    override fun onConfigurationChanged(new: Configuration) {
        super.onConfigurationChanged(new)
        theme.rebase()
        if (!dead && full == null) { if (stale()) rebuild() else changed() }
    }

    fun applyLook() {
        if (SDK_INT >= 31) getSystemService(UiModeManager::class.java).setApplicationNightMode(when (prefs.text("look")) {
            "light" -> UiModeManager.MODE_NIGHT_NO
            "dark" -> UiModeManager.MODE_NIGHT_YES
            else -> UiModeManager.MODE_NIGHT_AUTO
        }) else { disk.flush(); recreate() }
    }

    private fun now() = System.currentTimeMillis()
    private fun saveTabs() { val text = tabs.toJson(); disk.save("session.json") { text } }

    // ---------- The window ----------

    private fun rebuild() {
        val shown = panel?.tag as? String
        closePanel(); endTool()
        pages.values.forEach { deck.removeView(it.view) }
        build()
        pages.values.forEach(::place)
        changed()
        if (shown == "settings") SettingsPanel(this).show()
        if (shown == "tabs") TabsPanel(this).show()
    }

    private var builtFor = Configuration()
    /** Turning the phone needs nothing new; other colours, sizes or words do. */
    private fun stale() = builtFor.diff(resources.configuration) and (ActivityInfo.CONFIG_UI_MODE or ActivityInfo.CONFIG_DENSITY or ActivityInfo.CONFIG_FONT_SCALE or ActivityInfo.CONFIG_LOCALE or ActivityInfo.CONFIG_LAYOUT_DIRECTION) != 0

    private fun build() {
        builtFor = Configuration(resources.configuration)
        ui = Ui(this)
        val p = ui.p
        deck = Deck(this)
        deck.visited = { v -> tabs.mate?.id?.takeIf { pages[it]?.view === v }?.let { id -> main.post { if (tabs.mate?.id == id) activate(id) } } }
        over = FrameLayout(this).also(ui::block)
        overKind = ""
        line = View(this).apply { setBackgroundColor(p.line); pivotX = 0f; importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO }
        soon = ui.text("", 14f).apply { background = ui.round(p.ground, 18, p.hairline); elevation = ui.dp(2).toFloat(); setPadding(ui.dp(16), 0, ui.dp(16), 0); visibility = View.GONE }
        top = FrameLayout(this).apply {
            addView(over, ui.fill()); addView(line, FrameLayout.LayoutParams(-1, ui.dp(3)))
            addView(soon, FrameLayout.LayoutParams(-2, ui.dp(36), Gravity.BOTTOM or Gravity.CENTER_HORIZONTAL).apply { setMargins(ui.dp(16), 0, ui.dp(16), ui.dp(12)) })
            card()
        }
        beyond = ui.text("", 16f, p.muted, 0).apply { gravity = Gravity.CENTER; setPadding(ui.dp(24), 0, ui.dp(24), 0); setBackgroundColor(p.ground); card() }
        deck.addView(beyond, Deck.Slot(0)); deck.addView(top, Deck.Slot(0)); deck.addView(divider(), Deck.Slot(3))
        card = FrameLayout(this).apply { addView(deck, ui.fill()) }
        backButton = ui.icon(R.drawable.ic_back, "Back") { page?.back() }
        warn = ui.text("Not secure", 14f, p.unsafe, medium = true).apply { setPadding(0, 0, ui.dp(8), 0) }
        veil = ui.text("Private", 14f, p.muted, medium = true).apply { setPadding(0, 0, ui.dp(8), 0) }
        // Long names lose their beginning: the end is what says whose site it is.
        name = ui.text("", 15f).apply { ellipsize = android.text.TextUtils.TruncateAt.START }
        pill = ui.row(veil, warn, name).apply {
            gravity = Gravity.CENTER; setPadding(ui.dp(16), 0, ui.dp(16), 0)
            ui.touch(this, 22, ui.round(p.ground, 22, p.hairline)); accessibilityDelegate = ui.asButton
            setOnClickListener { AddressPanel(this@MainActivity).show() }
            setOnTouchListener(swipes())
        }
        count = ui.text("1", 13f, p.ink, medium = true).apply { gravity = Gravity.CENTER; background = ui.round(Color.TRANSPARENT, 7, p.ink) }
        val tabsButton = FrameLayout(this).apply {
            addView(count, FrameLayout.LayoutParams(ui.dp(24), ui.dp(24), Gravity.CENTER)); ui.touch(this, 24)
            accessibilityDelegate = ui.asButton; setOnClickListener { TabsPanel(this@MainActivity).show() }
            count.importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO
        }
        bar = ui.row(backButton).apply {
            setPadding(ui.dp(6), ui.dp(4), ui.dp(6), ui.dp(4))
            addView(pill, LinearLayout.LayoutParams(0, ui.dp(44), 1f).apply { marginStart = ui.dp(2); marginEnd = ui.dp(2) })
            addView(tabsButton, LinearLayout.LayoutParams(ui.dp(48), ui.dp(48)))
            addView(ui.icon(R.drawable.ic_menu, "Menu") { MenuPanel(this@MainActivity).show() })
        }
        foot = FrameLayout(this).apply { addView(bar) }
        val column = ui.column(card, foot)
        card.layoutParams = LinearLayout.LayoutParams(-1, 0, 1f)
        root = FrameLayout(this).apply { setBackgroundColor(p.frame); addView(column, ui.fill()) }
        setContentView(root)
        root.setOnApplyWindowInsetsListener { _, i -> inset(i); i }
        shape()
        bars(false)
        root.requestApplyInsets()
    }

    /** The card's margins, and the settings that change them. */
    fun shape() {
        val gap = if (prefs.on("layout.cards")) ui.dp(8) else 0
        (card.layoutParams as LinearLayout.LayoutParams).setMargins(gap, gap, gap, 0)
        card.requestLayout()
        for (v in pages.values.map { it.view } + top + beyond) v.invalidateOutline()
        overKind = ""
        changed()
    }

    /** Rounded like a card, if cards are wanted. */
    private fun View.card() {
        outlineProvider = object : ViewOutlineProvider() {
            override fun getOutline(v: View, o: Outline) = o.setRoundRect(0, 0, v.width, v.height, if (prefs.on("layout.cards")) ui.dp(14).toFloat() else 0f)
        }
        clipToOutline = true
    }

    /** The handle between two pages. Pulled to an edge, it leaves the larger one alone; two taps make them even. */
    @SuppressLint("ClickableViewAccessibility")
    private fun divider() = object : View(this) {
        private val ink = android.graphics.Paint(android.graphics.Paint.ANTI_ALIAS_FLAG).apply { color = ui.p.faint }
        /** A short bar in the middle of what the finger can reach. */
        override fun onDraw(c: android.graphics.Canvas) {
            val x = width / 2f; val y = height / 2f; val long = ui.dp(18).toFloat(); val thin = ui.dp(2).toFloat()
            if (deck.across) c.drawRoundRect(x - thin, y - long, x + thin, y + long, thin, thin, ink) else c.drawRoundRect(x - long, y - thin, x + long, y + thin, thin, thin, ink)
        }
    }.apply {
        contentDescription = "Divider between the two pages"
        accessibilityDelegate = ui.asButton
        setOnClickListener { tabs.ratio = 0.5f; deck.ratio = 0.5f; deck.requestLayout(); saveTabs() }
        var from = 0f; var moved = false; var tapped = 0L
        setOnTouchListener { v, e ->
            val all = IntArray(2).also(deck::getLocationOnScreen)
            val at = if (deck.across) (e.rawX - all[0]) / deck.width else (e.rawY - all[1]) / deck.height
            when (e.actionMasked) {
                MotionEvent.ACTION_DOWN -> { from = at; moved = false }
                MotionEvent.ACTION_MOVE -> if (moved || Math.abs(at - from) > 0.02f) { moved = true; tabs.ratio = at; deck.ratio = tabs.ratio; deck.requestLayout() }
                MotionEvent.ACTION_UP -> when {
                    !moved -> { if (e.eventTime - tapped < 400) v.performClick(); tapped = e.eventTime }
                    at < 0.1f || at > 0.9f -> { val (a, b) = tabs.pair ?: return@setOnTouchListener true; activate(if (at < 0.1f) b else a); unsplit() }
                    else -> saveTabs()
                }
            }
            true
        }
    }

    /** Along the pill to the tab before or after, up from it to the list of them. */
    @SuppressLint("ClickableViewAccessibility")
    private fun swipes(): View.OnTouchListener {
        var x = 0f; var y = 0f
        return View.OnTouchListener { v, e ->
            if (e.actionMasked == MotionEvent.ACTION_DOWN) { x = e.rawX; y = e.rawY }
            val dx = e.rawX - x; val dy = e.rawY - y; val far = ui.dp(36)
            val up = -dy > far && -dy > Math.abs(dx)
            if (e.actionMasked != MotionEvent.ACTION_UP || !up && (Math.abs(dx) < far || Math.abs(dx) < Math.abs(dy))) return@OnTouchListener false
            MotionEvent.obtain(e).let { it.action = MotionEvent.ACTION_CANCEL; v.onTouchEvent(it); it.recycle() }
            if (up) TabsPanel(this).show() else tabs.beyond(if (dx < 0) 1 else -1)?.let { activate(it.id) }
            true
        }
    }

    /** While a page is typed into it has the room of both. */
    private var solo = false

    /** A finger on the page beside puts that one in front, and then does what it came to do. */
    override fun dispatchTouchEvent(e: MotionEvent): Boolean {
        val mate = tabs.mate
        if (e.actionMasked == MotionEvent.ACTION_DOWN && mate != null && !dead && panel == null && full == null && !solo) {
            val at = IntArray(2).also(deck::getLocationOnScreen)
            if (deck.at(e.rawX - at[0], e.rawY - at[1]) == other()) activate(mate.id)
        }
        return super.dispatchTouchEvent(e)
    }

    private fun mine() = if (tabs.mate == null) 0 else if (tabs.pair?.first == tabs.active) 1 else 2
    private fun other() = 3 - mine()

    /** A private page stays out of the pictures Android takes for its list of apps. */
    private fun veil() {
        val on = front?.secret == true || tabs.mate?.secret == true || panel?.tag in listOf("tabs", "pick") && tabs.all.any { it.secret }
        window.setFlags(if (on && !BuildConfig.DEBUG) WindowManager.LayoutParams.FLAG_SECURE else 0, WindowManager.LayoutParams.FLAG_SECURE)
    }

    /** What the phone's own bars and keyboard take, for the window and the panel over it. */
    private var edges = Insets.NONE

    @Suppress("DEPRECATION")
    private fun inset(i: WindowInsets) {
        // Behind a full-screen video everything waits as it was.
        if (full != null) return
        if (SDK_INT >= 30) {
            val s = i.getInsets(WindowInsets.Type.systemBars() or WindowInsets.Type.displayCutout())
            edges = Insets.max(s, i.getInsets(WindowInsets.Type.ime()))
            typing = i.isVisible(WindowInsets.Type.ime())
        } else {
            edges = i.systemWindowInsets
            typing = edges.bottom > ui.dp(120)
        }
        for (v in listOfNotNull(root.getChildAt(0), panel)) v.setPadding(edges.left, edges.top, edges.right, edges.bottom)
        bar.visibility = if (tool != null) View.GONE else View.VISIBLE
        // While something is typed into a page, the page needs the room; whose page it is stays in sight.
        val slim = typing && panel == null
        for (n in 0 until bar.childCount) bar.getChildAt(n).let { if (it !== pill) it.visibility = if (slim) View.GONE else View.VISIBLE }
        val tall = ui.dp(if (slim) 30 else 44)
        if (pill.layoutParams.height != tall) { pill.layoutParams.height = tall; pill.requestLayout() }
        // Two pages above each other leave too little for one that is typed into.
        val alone = slim && !deck.across
        if (alone != solo) { solo = alone; changed() }
    }

    @Suppress("DEPRECATION")
    private fun bars(hidden: Boolean) {
        if (SDK_INT >= 30) window.insetsController?.run {
            val light = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS or WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS
            setSystemBarsAppearance(if (ui.p.dark) 0 else light, light)
            systemBarsBehavior = WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            if (hidden) hide(WindowInsets.Type.systemBars()) else show(WindowInsets.Type.systemBars())
        } else {
            var flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE or View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
            if (!ui.p.dark) flags = flags or View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR or View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR
            if (hidden) flags = flags or View.SYSTEM_UI_FLAG_FULLSCREEN or View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
            window.decorView.systemUiVisibility = flags
        }
    }

    /** Draws what is true now. Called after anything happened. */
    fun changed() {
        if (!::card.isInitialized) return
        val tab = front ?: return
        val page = page
        val problem = page?.problem
        val url = problem?.url ?: tab.url
        val pending = page?.pending
        veil()
        veil.visibility = if (tab.secret && !Fortress.ON) View.VISIBLE else View.GONE
        val shown = Address.shown(url)
        // The page in the card keeps its own name until another one really is there; what is on its way is named on its own.
        val coming = pending?.let { "Opening ${Address.tail(Address.host(it))}\u2026" }
        val words = when {
            coming != null && url.isEmpty() -> coming
            url.isEmpty() -> "Search or enter address"
            else -> shown.name + if (shown.name == "about:") "blank" else ""
        }
        name.text = words
        soon.text = coming.orEmpty()
        soon.visibility = if (coming != null && url.isNotEmpty()) View.VISIBLE else View.GONE
        name.setTextColor(if (url.isEmpty()) ui.p.muted else ui.p.ink)
        warn.visibility = if (shown.insecure) View.VISIBLE else View.GONE
        pill.contentDescription = "Address: " + (if (tab.secret) "private, " else "") + (if (warn.visibility == View.VISIBLE) "not secure, " else "") + words
        count.text = if (tabs.all.size > 99) ":)" else tabs.all.size.toString()
        (count.parent as View).contentDescription = "Tabs, ${tabs.all.size} open"
        val canBack = page != null && (page.view.canGoBack() || problem != null || pending != null)
        backButton.isEnabled = canBack
        backButton.alpha = if (canBack) 1f else 0.3f
        // After a failure the engine may go on counting towards a page that never comes.
        val progress = if (problem != null && pending == null) 100 else page?.progress ?: 100
        line.visibility = if (prefs.on("fold.loadingLine") && progress < 100) View.VISIBLE else View.GONE
        line.scaleX = maxOf(progress, 5) / 100f

        val kind = kind(tab)
        if (kind != overKind) {
            overKind = kind
            over.removeAllViews()
            over.background = null
            when {
                kind == "blank" -> home()
                kind == "stuck" -> note("This page stopped working", "It ran into trouble twice in a row.", "Try again") { stuck -= tab.id; activate(tab.id) }
                problem?.certificate == true -> note("This connection isn't private", "${Address.host(problem.url)} couldn't prove that it is the real site, so Drift didn't open it. Somebody on the way may be pretending to be it, or its certificate has run out.", "Try again") { this.page?.reload() }
                problem != null -> note("${Address.host(problem.url)} didn't open", problem.text, "Try again") { this.page?.reload() }
            }
            over.visibility = if (kind == "page") View.GONE else View.VISIBLE
            // The blank tab has the same field in its middle.
            pill.visibility = if (kind == "blank") View.INVISIBLE else View.VISIBLE
        }
        val mate = tabs.mate?.takeIf { !solo }
        val beside = mate?.let(::kind)
        deck.split = mate != null
        deck.across = resources.configuration.orientation == Configuration.ORIENTATION_LANDSCAPE
        deck.ratio = tabs.ratio
        val here = if (mate == null) 0 else mine()
        for ((id, p) in pages) {
            // Keys go to the page in front alone.
            p.view.isFocusable = id == tab.id; p.view.isFocusableInTouchMode = id == tab.id
            deck.slot(p.view, if (id == tab.id) here else if (id == mate?.id) other() else 0)
            p.view.visibility = if (id == tab.id && kind == "page" || id == mate?.id && beside == "page") View.VISIBLE else View.INVISIBLE
        }
        deck.slot(top, here)
        top.foreground = if (mate == null) null else android.graphics.drawable.GradientDrawable().apply { cornerRadius = if (prefs.on("layout.cards")) ui.dp(14).toFloat() else 0f; setStroke(ui.dp(2), ui.p.line) }
        if (mate != null) deck.slot(beyond, other())
        beyond.visibility = if (beside == null || beside == "page") View.GONE else View.VISIBLE
        if (beside != null) beyond.text = if (beside == "blank") "Tap to choose a page" else "This page didn't open. Tap to see why."
        deck.requestLayout()
        (panel?.getTag(R.id.refresh) as? Runnable)?.run()
    }

    private fun kind(tab: Tab): String {
        val page = pages[tab.id]
        val problem = page?.problem
        return when {
            tab.id in stuck -> "stuck"
            problem != null -> "problem ${problem.url} ${problem.certificate}"
            tab.url.isEmpty() && (page == null || page.pending == null) -> "blank"
            else -> "page"
        }
    }

    private fun home() {
        val field = ui.text("Search or enter address", 16f, ui.p.muted).apply {
            setPadding(ui.dp(20), 0, ui.dp(20), 0); ui.touch(this, 14, ui.round(ui.p.ground, 14, ui.p.hairline)); accessibilityDelegate = ui.asButton
            setOnClickListener { AddressPanel(this@MainActivity).show() }
        }
        over.background = ui.wall(prefs)
        over.addView(field, FrameLayout.LayoutParams(-1, ui.dp(52), Gravity.CENTER).apply { setMargins(ui.dp(24), 0, ui.dp(24), 0) })
    }

    private fun note(title: String, text: String, does: String, click: () -> Unit) {
        over.setBackgroundColor(ui.p.ground)
        val column = ui.column(ui.text(title, 21f, lines = 0, medium = true), ui.text(text, 16f, ui.p.muted, 0).apply { setPadding(0, ui.dp(10), 0, ui.dp(22)) })
        column.addView(ui.button(does, true, click), LinearLayout.LayoutParams(-2, -2))
        over.addView(column, FrameLayout.LayoutParams(-1, -2, Gravity.CENTER).apply { setMargins(ui.dp(28), 0, ui.dp(28), 0) })
    }

    // ---------- Panels ----------

    /** Shows one panel over everything. `refresh` runs after anything changed; `back` replaces closing. */
    fun show(kind: String, view: View, refresh: Runnable? = null, back: (() -> Unit)? = null) {
        closePanel(); endTool()
        view.tag = kind
        view.setTag(R.id.refresh, refresh)
        ui.block(view)
        view.setPadding(edges.left, edges.top, edges.right, edges.bottom)
        panel = view
        panelBack = back
        root.getChildAt(0).importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        root.addView(view, ui.fill())
        veil()
        if (!prefs.on("motion.instant")) { view.alpha = 0f; view.animate().alpha(1f).setDuration(120).start() }
    }

    fun closePanel() {
        val old = panel ?: return
        panel = null; panelBack = null
        veil()
        keyboard(old, false)
        root.getChildAt(0).importantForAccessibility = View.IMPORTANT_FOR_ACCESSIBILITY_AUTO
        if (prefs.on("motion.instant")) root.removeView(old) else old.animate().alpha(0f).setDuration(90).withEndAction { root.removeView(old) }.start()
    }

    fun keyboard(v: View, on: Boolean) {
        val keys = getSystemService(InputMethodManager::class.java)
        if (on) { v.requestFocus(); v.postDelayed({ keys.showSoftInput(v, 0) }, 60) } else keys.hideSoftInputFromWindow(v.windowToken, 0)
    }

    fun say(text: String) = Toast.makeText(this, text, Toast.LENGTH_LONG).show()

    // ---------- Tabs ----------

    /** A new blank tab, not yet in front. */
    private fun blank(secret: Boolean = false) = tabs.add(prefs.text("tabs.newPlace"), now = now(), secret = secret)

    private fun untouched(t: Tab) = t.url.isEmpty() && t.wanted.isEmpty() && !t.pinned && pages[t.id] == null

    fun newTab(secret: Boolean = Fortress.ON) {
        closePanel()
        if (front?.let { untouched(it) && it.secret == secret } != true) activate(blank(secret).id)
        AddressPanel(this).show()
    }

    fun activate(id: Int) {
        if (id != tabs.active || panel == null) { if (full != null) leaveFullScreen(); endTool() }
        if (id != tabs.active) asks.hush()
        if (!tabs.activate(id, now())) return
        for (tab in listOfNotNull(front, tabs.mate)) if ((tab.url.isNotEmpty() || tab.wanted.isNotEmpty()) && pages[tab.id] == null && tab.id !in stuck) wake(tab)
        rouse()
        saveTabs()
        rest(6)
        changed()
    }

    /** Loads the engine for the first page. False when the phone's engine won't start. */
    private fun start(): Boolean {
        if (running) return true
        if (dead) return false
        try { Drift.wipe(this); Fortress.starting(true); Drift.watchWorkers(); Drift.tidy(); android.webkit.WebView(this).destroy() } catch (e: Exception) { noEngine(); return false } finally { Fortress.starting(false) }
        running = true
        return true
    }

    private fun make(tab: Tab) = Page(this, tab).also { pages[tab.id] = it; place(it) }
    private fun place(p: Page) { p.view.visibility = View.INVISIBLE; p.view.card(); deck.addView(p.view, 0, Deck.Slot(0)) }

    private fun wake(tab: Tab) {
        if (!start()) return
        val p = make(tab)
        val past = resting.remove(tab.id)
        if (tab.wanted.isNotEmpty()) return p.open(tab.wanted)
        if (past == null || p.view.restoreState(past) == null) p.go(tab.url)
    }

    /** Opens what the user chose in the tab in front. */
    fun open(url: String) {
        val tab = front ?: return
        closePanel()
        stuck -= tab.id
        (pages[tab.id] ?: if (start()) make(tab) else return).open(url)
        saveTabs()
    }

    fun openBehind(from: Page, url: String) {
        val tab = blank(from.tab.secret)
        tab.opener = from.tab.id
        make(tab).apply { open(url) }
        say("Opened in a new tab")
        saveTabs(); changed()
    }

    // ---------- Two pages at once ----------

    /** Shows another tab beside the one in front. */
    fun beside(id: Int) {
        if (!tabs.split(tabs.active, id)) return
        activate(tabs.active)
    }

    fun chooseBeside() { if (tabs.all.size > 1) TabsPanel(this, true).show() else besideNew() }

    fun besideNew() {
        val first = tabs.active
        val tab = blank(front?.secret == true)
        tabs.split(first, tab.id)
        activate(tab.id)
        AddressPanel(this).show()
    }

    private fun openBeside(from: Page, url: String) {
        val tab = blank(from.tab.secret)
        tab.opener = from.tab.id
        make(tab).open(url)
        beside(tab.id)
    }

    fun swap() { tabs.swap(); saveTabs(); changed() }

    fun unsplit() {
        tabs.mate?.used = now()
        tabs.unsplit()
        rouse()
        saveTabs(); changed()
    }

    // ---------- Private tabs ----------

    /** With the last private tab goes what its sites kept. */
    private fun forget() { if (tabs.all.none { it.secret }) Drift.forget() }

    fun closeSecrets() {
        val front = tabs.front
        for (t in tabs.all.filter { it.secret && it != front }) closeTab(t.id)
        if (front?.secret == true) closeTab(front.id)
    }

    /** Lets the site in front run its scripts, or stops it from now on. */
    fun turnScripts() {
        closePanel()
        val host = Address.host(front?.url.orEmpty()).ifEmpty { return }
        if (!Page.SCRIPTS) return say("Update Android System WebView first: this one can't hide your phone from scripts")
        val on = Fortress.turn(host)
        pages.values.forEach(Page::settings)
        say(if (on) "${Fortress.site(host)} may run scripts until you close Fortress" else "Scripts are blocked on ${Fortress.site(host)}")
        pages.values.filter { Fortress.site(host) == Fortress.site(Address.host(it.tab.url)) }.forEach { it.renew(it.tab.url) }
    }

    fun closeOthers(id: Int) {
        for (t in tabs.all.filter { it.id != id && !it.pinned && it.id != tabs.active }) closeTab(t.id)
        front?.let { if (it.id != id && !it.pinned) closeTab(it.id) }
    }

    /** A window a page opened after a tap. It is nobody's page yet, and says so. */
    fun popup(from: Page): Page {
        val tab = tabs.add("next", "about:blank", now = now(), secret = from.tab.secret)
        tab.opener = from.tab.id
        val page = make(tab)
        // The engine is still busy with the page that asked.
        main.post { if (tabs.find(tab.id) != null) activate(tab.id) }
        return page
    }

    fun closeTab(id: Int) {
        val next = tabs.close(id, prefs.on("tabs.closeGoesBack"))
        drop(id)
        forget()
        if (next == null) activate(blank().id) else if (next.id != tabs.active) activate(next.id)
        saveTabs(); changed()
    }

    private fun drop(id: Int) {
        if (fullPage?.tab?.id == id) leaveFullScreen()
        pages.remove(id)?.close()
        resting -= id; crashes -= id; stuck -= id
    }

    fun pin(tab: Tab) { tabs.setPinned(tab.id, !tab.pinned); saveTabs(); changed() }

    fun reopen() {
        val c = tabs.closed.removeLastOrNull() ?: return say("No closed tab to bring back")
        closePanel()
        val tab = tabs.add(prefs.text("tabs.newPlace"), c.url, c.title, now())
        activate(tab.id)
    }

    /** Puts pages away until so many are left: the longest unseen first, never one that is busy or tied to another. */
    private fun rest(keep: Int) {
        val tied = tabs.all.filter { it.id in pages && it.opener in pages }.flatMap { listOf(it.id, it.opener) }.toSet()
        val old = pages.values.filter { it.tab.id != tabs.active && it !in shown() && it.tab.id !in tied && it.pending == null }.sortedBy { it.tab.used }
        for (p in old.take(maxOf(0, pages.size - keep))) p.eval(Scripts.BUSY) { answer ->
            if (answer != "idle" || pages[p.tab.id] !== p || p in shown()) return@eval
            Bundle().let { if (p.view.saveState(it) != null) resting[p.tab.id] = it }
            pages.remove(p.tab.id)
            p.close()
        }
    }

    fun has(p: Page) = pages[p.tab.id] === p
    fun icon(tab: Tab) = pages[tab.id]?.icon

    // ---------- What pages say ----------

    fun arrived(p: Page) { saveTabs(); changed() }

    /** The document that was there is gone. */
    fun left(p: Page) { if (isFront(p)) endTool() }

    fun gone(p: Page) {
        if (fullPage === p) leaveFullScreen()
        if (pages[p.tab.id] !== p) return p.close()
        val id = p.tab.id
        pages -= id
        p.close()
        if (id != tabs.active && id != tabs.mate?.id) return
        if (id == tabs.active) endTool()
        val again = now() - (crashes[id] ?: 0) < 15_000
        crashes[id] = now()
        if (again) stuck += id
        if ((p.tab.url.isNotEmpty() || p.tab.wanted.isNotEmpty()) && !again) wake(p.tab)
        changed()
    }

    /** An address that belongs to another app. The user tapped it, and is asked first. */
    fun leave(from: Page, url: String, mainFrame: Boolean) {
        if (url.length > LONGEST) return
        val target = outside(url)
        val fallback = target?.second?.takeIf { mainFrame && Address.isWeb(it) }
        if (target == null) return
        val (intent) = target
        // A web address in an app's clothes, for no app in particular: the page goes there itself, not Drift on its behalf.
        if (intent.`package` == null && Address.isWeb(intent.dataString.orEmpty())) { if (mainFrame) from.eval("location.href=" + org.json.JSONObject.quote(intent.dataString)); return }
        val scheme = intent.data?.scheme ?: Address.split(url)?.first
        val what = when (scheme) { "tel" -> "your phone app"; "mailto" -> "your mail app"; "sms", "smsto" -> "your messages"; "geo" -> "your maps"; "market" -> "the app store"; else -> "another app" }
        val site = Address.host(from.tab.url).ifEmpty { Address.host(tabs.find(from.tab.opener)?.url.orEmpty()) }.ifEmpty { "This page" }
        val tidy = { if (from.empty) closeTab(from.tab.id) }
        asks.ask("Open $what?", "$site wants to leave Drift.\n\n${(intent.dataString ?: url).take(200)}", "Open", refuse = tidy, dismissed = tidy) {
            try { startActivity(intent); tidy() } catch (_: ActivityNotFoundException) {
                // Asked for by the page itself, so the site sees where the request came from.
                if (fallback != null) from.eval("location.href=" + org.json.JSONObject.quote(fallback)) else say("No app on this phone opens that")
            } catch (_: RuntimeException) { say("That app doesn't take links from a browser") }
        }
    }

    /** The intent for an outside address, unable to name a part of an app or to carry permissions; and where to go without the app. */
    private fun outside(url: String): Pair<Intent, String?>? {
        val named = url.startsWith("intent:", true)
        val i = try { if (named) Intent.parseUri(url, Intent.URI_INTENT_SCHEME) else Intent(Intent.ACTION_VIEW, Uri.parse(url)) } catch (_: Exception) { return null }
        if (!Step.mayLeave(i.data?.scheme) || i.`package` == packageName) return null
        val fallback = i.getStringExtra("browser_fallback_url")
        i.component = null
        i.selector = null
        i.clipData = null
        i.flags = Intent.FLAG_ACTIVITY_NEW_TASK
        i.addCategory(Intent.CATEGORY_BROWSABLE)
        i.removeExtra("browser_fallback_url")
        if (i.data?.scheme?.lowercase() == "mailto" && !named) i.action = Intent.ACTION_SENDTO
        return i to fallback
    }

    fun held(p: Page, link: String, image: String) {
        if (!isFront(p)) return
        val rows = ArrayList<Pair<String, () -> Unit>>()
        if (Address.isWeb(link)) { rows += "Open in new tab" to { openBehind(p, link) }; rows += "Open in split view" to { openBeside(p, link) }
            if (Drift.canHide && !p.tab.secret) rows += "Open in private tab" to { activate(blank(true).id); open(link) }
            rows += "Share link" to { share(link) } }
        if (Address.isWeb(image)) rows += "Save picture" to { download(p, image, p.view.settings.userAgentString, null, null, Address.origin(image) == Address.origin(p.tab.url)) }
        if (rows.isEmpty()) return
        android.app.AlertDialog.Builder(this).setTitle((if (Address.isWeb(link)) link else image).take(200)).setItems(rows.map { it.first }.toTypedArray()) { _, i -> rows[i].second() }.show()
    }

    fun share(url: String) = if (url.length > LONGEST) say("That address is too long to share")
        else startActivity(Intent.createChooser(Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url), null))

    // ---------- Downloads and files ----------

    /** `known`: the address itself answers, for its own site. Android's downloader takes the cookies along wherever it is sent on. */
    fun download(p: Page, url: String, agent: String?, disposition: String?, type: String?, known: Boolean = true) {
        changed()
        if (p.empty) main.post { closeTab(p.tab.id) } else if (!isFront(p)) return
        if (Fortress.refuses(url)) return say("Not saved: ${Address.host(url)} would send it unprotected")
        if (!Address.isWeb(url)) return say("Drift can't save this file: the page made it itself")
        val file = Address.fileName(URLUtil.guessFileName(url, disposition, type))
        asks.ask("Save $file?", "From ${Address.host(url)}, into Downloads." + if (Fortress.ON && Fortress.risky(file)) "\n\nThis kind of file can do harm when it is opened, and nobody has checked it." else "", "Save") {
            try {
                val request = DownloadManager.Request(Uri.parse(url)).setTitle(file).setDestinationInExternalPublicDir(Environment.DIRECTORY_DOWNLOADS, file)
                    .setNotificationVisibility(DownloadManager.Request.VISIBILITY_VISIBLE_NOTIFY_COMPLETED)
                if (!type.isNullOrEmpty()) request.setMimeType(type)
                if (!agent.isNullOrEmpty()) request.addRequestHeader("User-Agent", agent)
                if (known) p.cookies.getCookie(url)?.let { request.addRequestHeader("Cookie", it) }
                getSystemService(DownloadManager::class.java).enqueue(request)
                say("Saving $file")
            } catch (_: Exception) { say("The file couldn't be saved") }
        }
    }

    fun showDownloads() = try { startActivity(Intent(DownloadManager.ACTION_VIEW_DOWNLOADS)) } catch (_: ActivityNotFoundException) { say("This phone has no Downloads app") }

    fun chooseFiles(p: Page, done: ValueCallback<Array<Uri>>, params: WebChromeClient.FileChooserParams): Boolean {
        if (!isFront(p)) return false
        files?.onReceiveValue(null)
        files = done
        val many = params.mode == WebChromeClient.FileChooserParams.MODE_OPEN_MULTIPLE
        return try { startActivityForResult(params.createIntent().putExtra(Intent.EXTRA_ALLOW_MULTIPLE, many), FILES); true } catch (_: ActivityNotFoundException) { files = null; say("No app on this phone picks files"); false }
    }

    @Deprecated("Deprecated in Java")
    override fun onActivityResult(request: Int, result: Int, data: Intent?) {
        if (request == ROLE) return changed()
        if (request == IMPORT || request == EXPORT) return data?.data?.takeIf { result == RESULT_OK && it.scheme == "content" }?.let { marksFile(it, request == IMPORT) } ?: Unit
        if (request != FILES) return
        val clip = data?.clipData
        val picked = if (result != RESULT_OK || data == null) emptyList() else if (clip != null) (0 until clip.itemCount).mapNotNull { clip.getItemAt(it).uri } else listOfNotNull(data.data)
        // Only what another app hands over; never a path, which could lead to Drift's own files.
        files?.onReceiveValue(picked.filter { it.scheme == "content" }.toTypedArray().ifEmpty { null })
        files = null
    }

    // ---------- Bookmarks, printing and the home screen ----------

    fun bookmark(tab: Tab) {
        if (store.marked(tab.url)) { store.unmark(tab.url); say("Bookmark removed") } else { store.mark(tab.url, tab.title); say("Bookmarked") }
    }

    fun importMarks() = pickFile(Intent(Intent.ACTION_OPEN_DOCUMENT).setType("text/html"), IMPORT)
    fun exportMarks() = if (store.marks().isEmpty()) say("There are no bookmarks to save") else pickFile(Intent(Intent.ACTION_CREATE_DOCUMENT).setType("text/html").putExtra(Intent.EXTRA_TITLE, "Drift bookmarks.html"), EXPORT)
    @Suppress("DEPRECATION")
    private fun pickFile(i: Intent, code: Int) = try { startActivityForResult(i.addCategory(Intent.CATEGORY_OPENABLE), code) } catch (_: ActivityNotFoundException) { say("No app on this phone picks files") }

    private fun marksFile(at: Uri, take: Boolean) {
        try {
            if (take) {
                val bytes = java.io.ByteArrayOutputStream()
                contentResolver.openInputStream(at)!!.use { s -> val part = ByteArray(65536); while (bytes.size() < 16_000_000) { val n = s.read(part); if (n < 0) break; bytes.write(part, 0, n) } }
                val n = store.importMarks(bytes.toString("UTF-8"))
                say(if (n == 0) "No new bookmarks in that file" else if (n == 1) "1 bookmark added" else "$n bookmarks added")
            } else {
                contentResolver.openOutputStream(at, "wt")!!.use { it.write(store.exportMarks().toByteArray()) }
                say("Bookmarks saved")
            }
        } catch (_: Exception) { say("That file couldn't be " + if (take) "read" else "written") }
    }

    fun print() {
        val p = page ?: return
        val name = p.tab.title.ifEmpty { Address.host(p.tab.url) }
        try { getSystemService(android.print.PrintManager::class.java).print(name, p.view.createPrintDocumentAdapter(name), null) } catch (_: RuntimeException) { say("This phone can't print") }
    }

    val canPlace get() = getSystemService(android.content.pm.ShortcutManager::class.java)?.isRequestPinShortcutSupported == true
    fun place() {
        val tab = front ?: return
        if (tab.url.length > 4000) return say("That address is too long")
        val icon = page?.icon?.let { android.graphics.drawable.Icon.createWithBitmap(it) } ?: android.graphics.drawable.Icon.createWithResource(this, R.mipmap.ic_launcher)
        val shortcut = android.content.pm.ShortcutInfo.Builder(this, tab.url).setShortLabel(tab.title.ifEmpty { Address.host(tab.url) }.take(40)).setIcon(icon)
            .setIntent(Intent(Intent.ACTION_VIEW, Uri.parse(tab.url), this, MainActivity::class.java)).build()
        getSystemService(android.content.pm.ShortcutManager::class.java).requestPinShortcut(shortcut, null)
    }

    override fun onRequestPermissionsResult(request: Int, names: Array<out String>, results: IntArray) { if (request == PERMISSIONS) asks.answered() }

    fun isDefault() = getSystemService(RoleManager::class.java).isRoleHeld(RoleManager.ROLE_BROWSER)
    @Suppress("DEPRECATION")
    fun becomeDefault() {
        try {
            if (isDefault()) startActivity(Intent(android.provider.Settings.ACTION_MANAGE_DEFAULT_APPS_SETTINGS))
            else startActivityForResult(getSystemService(RoleManager::class.java).createRequestRoleIntent(RoleManager.ROLE_BROWSER), ROLE)
        } catch (_: ActivityNotFoundException) { say("This phone keeps that choice in its own settings") }
    }

    // ---------- Full screen ----------

    fun fillScreen(p: Page, view: View, done: WebChromeClient.CustomViewCallback) {
        if (!isFront(p) || full != null) return done.onCustomViewHidden()
        closePanel(); endTool()
        full = view; fullPage = p; fullDone = done
        val black = FrameLayout(this).apply { setBackgroundColor(Color.BLACK); isClickable = true; addView(view, ui.fill()) }
        root.addView(black, ui.fill())
        bars(true)
        root.requestApplyInsets()
        // A page that fills the screen could draw a browser of its own.
        say("${Address.tail(Address.shown(p.tab.url).name)} fills the screen. Go back to leave.")
    }

    fun leaveFullScreen() {
        val view = full ?: return
        val done = fullDone
        full = null; fullPage = null; fullDone = null
        val black = view.parent as ViewGroup
        black.removeAllViews()
        root.removeView(black)
        bars(false)
        done?.onCustomViewHidden()
        root.requestApplyInsets()
        // The phone may have gone dark meanwhile.
        if (stale()) rebuild() else changed()
    }

    val canFloat get() = packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)

    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (full == null || !prefs.on("float.away") || !canFloat) return
        try { enterPictureInPictureMode(PictureInPictureParams.Builder().setAspectRatio(Rational(16, 9)).build()) } catch (_: IllegalStateException) { }
    }

    // ---------- Back ----------

    fun back() {
        if (dead) return finish()
        val tab = front
        when {
            full != null -> leaveFullScreen()
            panel != null -> panelBack?.invoke() ?: closePanel()
            tool != null -> endTool()
            page?.reading == true -> read()
            page?.back() == true -> {}
            tab != null && !tab.pinned && (tab.opener != 0 || tab.visitor) -> { closeTab(tab.id); if (tab.visitor) moveTaskToBack(true) }
            else -> moveTaskToBack(true)
        }
    }

    @Deprecated("Deprecated in Java")
    @Suppress("MissingSuperCall", "GestureBackNavigation")
    override fun onBackPressed() = back()

    // ---------- Tools that take the pill's place ----------

    private fun tool(view: View, end: () -> Unit) {
        endTool()
        tool = view; toolEnd = end
        bar.visibility = View.GONE
        foot.addView(view, FrameLayout.LayoutParams(-1, -2))
    }

    private fun endTool() {
        val old = tool ?: return
        val end = toolEnd
        tool = null; toolEnd = null; found = null
        keyboard(old, false)
        foot.removeView(old)
        bar.visibility = View.VISIBLE
        end?.invoke()
    }

    fun find() {
        closePanel()
        val p = page ?: return
        val tally = ui.text("", 14f, ui.p.muted)
        val field = EditText(this).apply {
            hint = "Find in page"; textSize = 16f; isSingleLine = true; background = null; setTextColor(ui.p.ink); setHintTextColor(ui.p.muted)
            imeOptions = EditorInfo.IME_ACTION_SEARCH or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING
            addTextChangedListener(typed { if (it.isEmpty()) { p.view.clearMatches(); tally.text = "" } else p.view.findAllAsync(it) })
            setOnEditorActionListener { _, _, _ -> p.view.findNext(true); true }
        }
        found = { at, all -> tally.text = if (field.text.isEmpty()) "" else if (all == 0) "None" else "${at + 1} of $all" }
        val row = ui.row(field, tally, ui.icon(R.drawable.ic_up, "Previous") { p.view.findNext(false) }, ui.icon(R.drawable.ic_down, "Next") { p.view.findNext(true) }, ui.icon(R.drawable.ic_close, "Close") { endTool() })
        row.setPadding(ui.dp(16), ui.dp(4), ui.dp(6), ui.dp(4))
        field.layoutParams = LinearLayout.LayoutParams(0, ui.dp(48), 1f)
        tool(row) { p.view.clearMatches() }
        keyboard(field, true)
    }

    fun found(p: Page, at: Int, all: Int) { if (isFront(p)) found?.invoke(at, all) }

    /** Tap a thing, see it marked, hide it. */
    fun hide() {
        closePanel()
        val p = page ?: return
        val origin = Address.origin(p.tab.url) ?: return say("Nothing can be hidden on this page")
        var selector = ""; var x = 0f; var y = 0f; var up = 0
        val words = ui.text("Tap what you want gone", 15f, lines = 2)
        fun mark() = p.eval(Scripts.pick(x, y, up)) { answer ->
            selector = answer.takeIf { it.length <= 1000 }.orEmpty()
            words.text = if (selector.isEmpty()) "Nothing there to hide" else "Hide this?"
        }
        val glass = View(this).apply {
            contentDescription = "Tap what you want gone"
            setOnTouchListener { v, e -> if (e.action == MotionEvent.ACTION_UP) { x = e.x / v.width; y = e.y / v.height; up = 0; mark(); v.performClick() }; true }
        }
        top.addView(glass, ui.fill())
        val row = ui.row(words, ui.button("Wider") { if (selector.isNotEmpty()) { up++; mark() } }, View(this), ui.button("Hide", true) {
            if (selector.isNotEmpty()) {
                val it = selector
                endTool()
                store.hide(origin, it)
                p.eval(Scripts.hide(listOf(it)))
                pages.values.forEach(Page::settings)
                say("Hidden on this site. The menu brings it back.")
            }
        }, ui.icon(R.drawable.ic_close, "Cancel") { endTool() })
        words.layoutParams = ui.rest()
        row.getChildAt(2).layoutParams = LinearLayout.LayoutParams(ui.dp(8), 1)
        row.setPadding(ui.dp(16), ui.dp(4), ui.dp(6), ui.dp(4))
        tool(row) { top.removeView(glass); p.eval(Scripts.UNPICK) }
    }

    fun hiddenHere() = Address.origin(front?.url.orEmpty())?.let { store.hidden(it).size } ?: 0
    fun unhide() {
        val origin = Address.origin(front?.url.orEmpty()) ?: return
        closePanel()
        asks.ask("Bring back everything hidden on ${Address.host(origin)}?", "Drift forgets what you hid on this site.", "Bring back") {
            store.unhide(origin); pages.values.forEach(Page::settings); page?.reload()
        }
    }

    fun read() {
        closePanel()
        val p = page ?: return
        p.eval(Scripts.READ) { p.reading = it == "opened"; if (it != "opened" && it != "closed") say("There is no article to read here") }
    }

    fun desktop() {
        closePanel()
        val p = page ?: return
        p.tab.desktop = !p.tab.desktop
        p.settings()
        // The same page, asked for anew under the other name.
        p.reload()
        saveTabs()
    }

    /** One step larger or smaller, kept for the site. */
    fun zoom(step: Int): Double {
        val host = Address.host(front?.url.orEmpty())
        val now = store.zoom(host) ?: prefs.num("pageZoom")
        val next = if (step > 0) Prefs.ZOOMS.firstOrNull { it > now + 0.001 } else if (step < 0) Prefs.ZOOMS.lastOrNull { it < now - 0.001 } else null
        if (next != null && host.isNotEmpty()) { store.zoom(host, next.takeIf { it != prefs.num("pageZoom") }); pages.values.forEach(Page::zoom) }
        return next ?: now
    }

    // ---------- Settings ----------

    /** After a setting changed. */
    fun apply(key: String) {
        when (key) {
            "look" -> applyLook()
            "shield" -> Drift.blocking = prefs.on("shield")
            "sites.keep", "privacy.gpc", "privacy.clickIDs", "pageZoom" -> pages.values.forEach(Page::settings)
            "layout.cards", "home.theme", "home.tuning" -> shape()
        }
        changed()
    }

    fun clear(what: String) = when (what) {
        "clear.history" -> asks.ask("Clear your history?", "Every address you have been to is forgotten, with the closed tabs. Open tabs, and the text size and hidden things of each site, stay.", "Clear") {
            store.clearHistory(); tabs.closed.clear(); saveTabs(); resting.clear(); pages.values.forEach { it.view.clearHistory() }; say("History cleared"); changed()
        }
        "clear.cookies" -> asks.ask("Clear cookies and sign-ins?", "You will be signed out of every site.", "Clear") {
            CookieManager.getInstance().removeAllCookies { CookieManager.getInstance().flush() }
            android.webkit.WebStorage.getInstance().deleteAllData()
            android.webkit.WebViewDatabase.getInstance(this).clearHttpAuthUsernamePassword()
            say("Cookies cleared")
        }
        else -> asks.ask("Clear the cache?", "Saved copies of pictures and files go. Pages load them again when they need them.", "Clear") {
            (page?.view ?: android.webkit.WebView(this)).let { it.clearCache(true); if (it.parent == null) it.destroy() }
            say("Cache cleared")
        }
    }

    override fun onKeyDown(code: Int, event: KeyEvent): Boolean {
        if (!dead && event.isCtrlPressed && event.repeatCount == 0) when (code) {
            KeyEvent.KEYCODE_L -> { AddressPanel(this).show(); return true }
            KeyEvent.KEYCODE_T -> { if (event.isShiftPressed) reopen() else newTab(); return true }
            KeyEvent.KEYCODE_N -> if (event.isShiftPressed && Drift.canHide) { newTab(true); return true }
            KeyEvent.KEYCODE_D -> front?.takeIf { Address.isWeb(it.url) }?.let { bookmark(it); return true }
            KeyEvent.KEYCODE_W -> { closeTab(tabs.active); return true }
            KeyEvent.KEYCODE_F -> { find(); return true }
            KeyEvent.KEYCODE_R -> { page?.reload(); return true }
        }
        return super.onKeyDown(code, event)
    }

    /** Addresses longer than this don't fit in what Android carries from app to app. */
    companion object { const val LONGEST = 100_000; const val FILES = 1; const val PERMISSIONS = 2; const val ROLE = 3; const val IMPORT = 4; const val EXPORT = 5 }
}
