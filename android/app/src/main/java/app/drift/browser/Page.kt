package app.drift.browser

import android.annotation.SuppressLint
import android.graphics.Bitmap
import android.net.Uri
import android.net.http.SslError
import android.os.Handler
import android.os.Looper
import android.os.Message
import android.view.View
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.webkit.*
import androidx.webkit.ScriptHandler
import androidx.webkit.UserAgentMetadata
import androidx.webkit.WebSettingsCompat
import androidx.webkit.WebViewCompat
import androidx.webkit.WebViewFeature
import org.json.JSONTokener

/** One tab's web view. It keeps `tab.url` the address of the document really on screen: that is written in `arrived` alone. */
@SuppressLint("SetJavaScriptEnabled")
class Page(private val host: MainActivity, val tab: Tab) {
    /** A page that didn't open. `arrivals` counts the engine's own error page, which carries the same address. */
    class Problem(val url: String, val certificate: Boolean, val text: String) { var arrivals = 0 }

    val view: WebView = object : WebView(host) {
        override fun onCreateInputConnection(info: EditorInfo): InputConnection? =
            super.onCreateInputConnection(info).also { if (tab.secret) info.imeOptions = info.imeOptions or EditorInfo.IME_FLAG_NO_PERSONALIZED_LEARNING }
    }
    /** A private tab's cookies are its own. The engine wants to know before anything else is done with the view. */
    val cookies: CookieManager = if (tab.secret) Drift.secret().let { WebViewCompat.setProfile(view, it.name); it.cookieManager } else CookieManager.getInstance()
    /** What the user asked for and hasn't got yet. */
    var pending: String? = null
        private set(to) { field = to; tab.wanted = to.orEmpty() }
    var problem: Problem? = null
        private set
    var progress = 100
        private set
    var reading = false
    var icon: Bitmap? = null
        private set

    /** The http address to go back to when its https version doesn't answer. */
    private var upgrade: String? = null
    private val late = Runnable { downgrade() }
    private val main = Handler(Looper.getMainLooper())
    private var refusedCertificate: String? = null
    /** Whether the engine began a new document that hasn't been counted as arrived. */
    private var begun = false
    /** A failed https address: the engine still reports its own error page there, after Drift has gone on to http. */
    private var stale: String? = null
    /** Places this document added to the history by itself. */
    private var added = 0

    /** How often this page asked for attention with a message, and whether the user has had enough. */
    var messages = 0
    var quiet = false

    // Read from the engine's own threads.
    @Volatile private var mainUrl = ""
    @Volatile private var pageHost = ""

    private val scripts = ArrayList<ScriptHandler>()

    init {
        view.settings.apply {
            javaScriptEnabled = true
            domStorageEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            mixedContentMode = WebSettings.MIXED_CONTENT_NEVER_ALLOW
            setSupportMultipleWindows(true)
            javaScriptCanOpenWindowsAutomatically = false
            builtInZoomControls = true
            displayZoomControls = false
            useWideViewPort = true
            loadWithOverviewMode = true
        }
        view.webViewClient = Client()
        view.webChromeClient = Chrome()
        view.setDownloadListener { url, agent, disposition, type, _ ->
            pending = null
            host.download(this, url, agent, disposition, type)
        }
        view.setFindListener { at, all, done -> if (done) host.found(this, at, all) }
        view.setOnLongClickListener { hold() }
        settings()
    }

    /** Everything that follows a setting. Scripts take hold at the next page. */
    fun settings() {
        cookies.setAcceptThirdPartyCookies(view, !host.prefs.on("sites.keep"))
        zoom()
        agent()
        scripts.forEach { it.remove() }
        scripts.clear()
        if (!SCRIPTS) return
        fun add(js: String, where: String = "*") { try { scripts += WebViewCompat.addDocumentStartJavaScript(view, js, setOf(where)) } catch (_: IllegalArgumentException) { } }
        if (host.prefs.on("privacy.gpc")) add(Scripts.PRIVACY_SIGNAL)
        if (host.prefs.on("privacy.clickIDs")) add(Scripts.CLICK_IDS)
        if (tab.desktop) add(Scripts.DESKTOP)
        // One script a site, so no page is told what was hidden on another.
        for ((origin, selectors) in host.store.hidden()) add(Scripts.hide(selectors), origin)
    }

    private fun agent() {
        val s = view.settings
        // Drift is a browser, not an app showing a page; sites turn the latter's sign-ins away.
        val own = WebSettings.getDefaultUserAgent(host).replace("; wv)", ")").replace("Version/4.0 ", "")
        val version = Regex("Chrome/(\\d+)").find(own)?.groupValues?.get(1) ?: "120"
        val wanted = if (tab.desktop) "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/$version.0.0.0 Safari/537.36" else own
        if (s.userAgentString == wanted) return
        s.userAgentString = wanted
        if (WebViewFeature.isFeatureSupported(WebViewFeature.USER_AGENT_METADATA)) {
            val brands = listOf("Chromium" to version, "Not;A=Brand" to "99").map { (name, v) -> UserAgentMetadata.BrandVersion.Builder().setBrand(name).setMajorVersion(v).setFullVersion("$v.0.0.0").build() }
            WebSettingsCompat.setUserAgentMetadata(s, UserAgentMetadata.Builder().setBrandVersionList(brands).setFullVersion("$version.0.0.0")
                .setMobile(!tab.desktop).setPlatform(if (tab.desktop) "Linux" else "Android").build())
        }
    }

    fun zoom() { view.settings.textZoom = Math.round((host.store.zoom(Address.host(tab.url)) ?: host.prefs.num("pageZoom")) * 100).toInt() }

    // ---------- Going places ----------

    /** An address the user typed, picked or brought from another app. Never one a page chose. */
    fun open(url: String) {
        val clean = if (host.prefs.on("privacy.clickIDs")) Address.withoutClickIds(url) ?: url else url
        val better = if (host.prefs.on("privacy.httpsFirst")) Address.upgraded(clean) else null
        go(better ?: clean)
        if (better != null) { upgrade = clean; tab.wanted = clean; main.postDelayed(late, 5000) }
    }

    /** A page Drift already had. */
    fun go(url: String) {
        settle()
        heard()
        problem = null
        pending = url
        progress = 5
        view.loadUrl(url)
        host.changed()
    }

    private fun heard() { messages = 0; quiet = false }
    private fun settle() { main.removeCallbacks(late); upgrade = null }

    private fun downgrade() { val back = upgrade ?: return; go(back) }

    fun reload() {
        val p = problem
        heard()
        problem = null
        // The engine's error page repeats the request as it was first made; without one there is only the address.
        if (p != null && p.arrivals == 0) go(p.url) else { progress = 5; view.reload(); host.changed() }
    }

    fun stop() { settle(); view.stopLoading(); pending = null; progress = 100; host.changed() }

    /** False when there is nothing to go back to. */
    fun back(): Boolean {
        settle()
        if (problem?.arrivals == 0) { problem = null; pending = null; progress = 100; host.changed(); return tab.url.isNotEmpty() }
        if (pending != null) { stop(); return true }
        if (!view.canGoBack()) return false
        problem = null
        pending = null
        view.goBack()
        return true
    }

    /** A document took the place of the last one. Nothing else may say where the tab is. */
    private fun arrived(url: String, reload: Boolean) {
        if (url == stale) { stale = null; return }
        val same = !begun
        begun = false
        if (same && pending != null) {
            // The page being left changed its own address. What was asked for is still on its way.
            tab.url = url
            host.arrived(this)
            return
        }
        settle()
        val p = problem
        val at = if (url.startsWith("chrome-error:")) p?.url ?: "about:blank" else url
        if (p != null && !(p.url == at && p.arrivals++ == 0)) problem = null
        pending = null
        if (Address.origin(at) != Address.origin(tab.url)) heard()
        tab.url = at
        pageHost = Address.host(at)
        zoom()
        if (problem == null) {
            if (!same) added = 0
            // A page that keeps changing its address may not push everything else out of the history.
            if (!tab.secret && !reload && (!same || ++added <= 20)) host.store.visit(at, System.currentTimeMillis())
            // Without scripts at the start of a page, hidden things go a moment later.
            if (!SCRIPTS) hideNow()
        }
        host.arrived(this)
    }

    private fun failed(url: String, certificate: Boolean, text: String) {

        val back = upgrade
        if (back != null && Address.host(back) == Address.host(url)) { stale = url; begun = false; return go(back) }
        pending = null
        progress = 100
        if (problem?.url != url) problem = Problem(url, certificate, text)
        tab.wanted = url
        host.changed()
    }

    /** A window that never got a page: it was only opened to hand over a file, or to start another app. */
    val empty get() = tab.opener != 0 && Address.origin(tab.url) == null && !view.canGoBack()

    fun eval(js: String, done: (String) -> Unit = {}) = view.evaluateJavascript(js) { done(try { JSONTokener(it ?: "null").nextValue() as? String ?: "" } catch (_: Exception) { "" }) }

    fun hideNow() { val all = Address.origin(tab.url)?.let(host.store::hidden).orEmpty(); if (all.isNotEmpty()) eval(Scripts.hide(all)) }

    fun close() {
        settle()
        (view.parent as? android.view.ViewGroup)?.removeView(view)
        view.destroy()
    }

    private fun hold(): Boolean {
        val hit = view.hitTestResult
        if (hit.type !in setOf(WebView.HitTestResult.SRC_ANCHOR_TYPE, WebView.HitTestResult.SRC_IMAGE_ANCHOR_TYPE, WebView.HitTestResult.IMAGE_TYPE)) return false
        view.requestFocusNodeHref(Handler(Looper.getMainLooper()) { m ->
            host.held(this, m.data.getString("url").orEmpty(), if (hit.type == WebView.HitTestResult.SRC_ANCHOR_TYPE) "" else m.data.getString("src").orEmpty())
            true
        }.obtainMessage())
        return true
    }

    // ---------- What the engine says ----------

    private inner class Client : WebViewClient() {
        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean {
            val url = request.url.toString()
            return when (Step.of(url, request.isForMainFrame, request.hasGesture(), host.isFront(this@Page))) {
                Step.LOAD -> { if (request.isForMainFrame) mainUrl = url; false }
                Step.REFUSE -> true
                Step.ASK -> { host.leave(this@Page, url, request.isForMainFrame); true }
            }
        }

        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse? {
            val url = request.url.toString()
            if (request.isForMainFrame) { mainUrl = url; return null }
            return if (Drift.blocking && Drift.blocker.blocks(url, pageHost, Address.host(mainUrl))) Drift.refusal() else null
        }

        override fun onPageStarted(view: WebView, url: String?, icon: Bitmap?) {
            stale = null
            begun = true;

            reading = false
            tab.title = ""
            this@Page.icon = null
            host.left(this@Page)
            host.changed()
        }

        override fun doUpdateVisitedHistory(view: WebView, url: String?, isReload: Boolean) = arrived(url ?: "about:blank", isReload)

        override fun onPageFinished(view: WebView, url: String?) {

            if (url == stale || pending.let { it != null && url == tab.url && Address.host(it) != Address.host(tab.url) }) return
            settle()
            pending = null
            progress = 100
            host.changed()
        }

        override fun onReceivedError(view: WebView, request: WebResourceRequest, error: WebResourceError) {
            if (!request.isForMainFrame) return
            val url = request.url.toString()
            val certificate = url == refusedCertificate
            failed(url, certificate, when (error.errorCode) {
                ERROR_HOST_LOOKUP -> "There is no site at this address, or the phone is offline."
                ERROR_CONNECT, ERROR_IO -> "The site didn't answer, or the phone is offline."
                ERROR_TIMEOUT -> "The site took too long to answer."
                ERROR_FAILED_SSL_HANDSHAKE -> "The site couldn't set up a private connection."
                ERROR_REDIRECT_LOOP -> "The site keeps sending Drift round in a circle."
                else -> "The page didn't open (${error.description})."
            })
        }

        /** Never let through, whatever the site. */
        override fun onReceivedSslError(view: WebView, handler: SslErrorHandler, error: SslError) {
            handler.cancel()
            if (error.url != mainUrl) return
            refusedCertificate = error.url
            failed(error.url, true, "")
        }

        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean { host.gone(this@Page); return true }
    }

    private inner class Chrome : WebChromeClient() {
        override fun onProgressChanged(view: WebView, now: Int) { progress = now; host.changed() }

        override fun onReceivedTitle(view: WebView, title: String?) {
            tab.title = Address.clean(title.orEmpty()).takeIf { it != tab.url && problem == null }.orEmpty()
            if (tab.title.isNotEmpty() && !tab.secret) host.store.title(tab.url, tab.title)
            host.changed()
        }

        override fun onReceivedIcon(view: WebView, bitmap: Bitmap?) { icon = bitmap; host.changed() }

        override fun onCreateWindow(view: WebView, dialog: Boolean, tapped: Boolean, message: Message): Boolean {
            if (!tapped || !host.isFront(this@Page)) return false
            val page = host.popup(this@Page) ?: return false
            (message.obj as WebView.WebViewTransport).webView = page.view
            message.sendToTarget()
            return true
        }

        override fun onCloseWindow(view: WebView) { if (tab.opener != 0) main.post { host.closeTab(tab.id) } }

        override fun onShowCustomView(view: View, done: CustomViewCallback) = host.fillScreen(this@Page, view, done)
        override fun onHideCustomView() = host.leaveFullScreen()

        override fun onPermissionRequest(request: PermissionRequest) = host.asks.permission(this@Page, request)
        override fun onPermissionRequestCanceled(request: PermissionRequest) = host.asks.cancelled(request)
        override fun onGeolocationPermissionsShowPrompt(origin: String, answer: GeolocationPermissions.Callback) = host.asks.location(this@Page, origin, answer)

        override fun onShowFileChooser(view: WebView, done: ValueCallback<Array<Uri>>, params: FileChooserParams): Boolean = host.chooseFiles(this@Page, done, params)

        // A page behind another may not put its words over the one in front.
        override fun onJsAlert(view: WebView, url: String?, text: String?, result: JsResult): Boolean { host.asks.message(this@Page, url, text, result, null); return true }
        override fun onJsConfirm(view: WebView, url: String?, text: String?, result: JsResult): Boolean { host.asks.message(this@Page, url, text, result, "Cancel"); return true }
        override fun onJsPrompt(view: WebView, url: String?, text: String?, value: String?, result: JsPromptResult): Boolean { host.asks.message(this@Page, url, text, result, "Cancel", value.orEmpty()); return true }
        override fun onJsBeforeUnload(view: WebView, url: String?, text: String?, result: JsResult): Boolean { host.asks.leaving(this@Page, result); return true }

        override fun getDefaultVideoPoster(): Bitmap = Bitmap.createBitmap(1, 1, Bitmap.Config.ARGB_8888)
    }

    companion object {
        /** Whether this phone's engine can run a script before a page's own. */
        val SCRIPTS by lazy { WebViewFeature.isFeatureSupported(WebViewFeature.DOCUMENT_START_SCRIPT) }
    }
}
