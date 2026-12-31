package app.drift.browser

import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import androidx.webkit.Profile
import androidx.webkit.ProfileStore
import androidx.webkit.WebStorageCompat
import androidx.webkit.WebViewFeature
import java.io.ByteArrayInputStream

/** What the engine's own threads read. */
object Drift {
    @Volatile var blocking = true
    @Volatile var blocker = Blocker("")

    fun refusal() = WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))

    /** A page with nothing in it, that takes the place of the one before. */
    fun empty() = WebResourceResponse("text/html", "utf-8", 200, "OK", mapOf("Cache-Control" to "no-store"), ByteArrayInputStream(ByteArray(0)))

    /** Requests a site's background script makes come from no page. */
    fun watchWorkers(of: ServiceWorkerController = ServiceWorkerController.getInstance()) = of.run {
        serviceWorkerWebSettings.allowFileAccess = false
        serviceWorkerWebSettings.allowContentAccess = false
        setServiceWorkerClient(object : ServiceWorkerClient() {
            override fun shouldInterceptRequest(request: WebResourceRequest) = if (blocking && blocker.blocks(request.url.toString())) refusal() else null
        })
    }

    // ---------- Fortress ----------

    private var clean = !Fortress.ON
    /** Before the engine starts, whatever the last time left is deleted, however it ended. */
    fun wipe(host: android.content.Context, again: Boolean = false) {
        if (clean && !again) return
        clean = true
        host.dataDir.listFiles { f -> f.name.startsWith("app_webview") || f.name == "app_textures" }?.forEach { it.deleteRecursively() }
        host.cacheDir.listFiles()?.forEach { it.deleteRecursively() }
    }

    // ---------- Private tabs ----------

    /** Off until it has been tried on a phone whose engine can keep one tab's cookies and storage apart from another's. */
    private const val TRIED = false
    val canHide by lazy { TRIED && WebViewFeature.isFeatureSupported(WebViewFeature.MULTI_PROFILE) }

    /** What the private tabs open now share, under a name never used before. */
    private var secret: String? = null

    fun secret(): Profile {
        val new = secret == null
        val name = secret ?: "private-${System.currentTimeMillis()}".also { secret = it }
        return ProfileStore.getInstance().getOrCreateProfile(name).also { if (new) watchWorkers(it.serviceWorkerController) }
    }

    /** The last private tab is gone, and everything its sites kept goes with it. */
    fun forget() {
        val profile = secret?.let { ProfileStore.getInstance().getProfile(it) }
        secret = null
        if (profile == null) return
        profile.cookieManager.removeAllCookies(null)
        profile.cookieManager.flush()
        if (WebViewFeature.isFeatureSupported(WebViewFeature.DELETE_BROWSING_DATA)) WebStorageCompat.deleteBrowsingData(profile.webStorage) { } else profile.webStorage.deleteAllData()
        profile.geolocationPermissions.clearAll()
    }

    /** The empty folders of earlier private tabs, and full ones if Android ended Drift too soon. The engine only lets go of them at a new start. */
    fun tidy() {
        if (canHide) for (name in ProfileStore.getInstance().allProfileNames) if (name.startsWith("private-") && name != secret) try { ProfileStore.getInstance().deleteProfile(name) } catch (_: IllegalStateException) { }
    }
}
