package app.drift.browser

import android.webkit.ServiceWorkerClient
import android.webkit.ServiceWorkerController
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import java.io.ByteArrayInputStream

/** What the engine's own threads read. */
object Drift {
    @Volatile var blocking = true
    @Volatile var blocker = Blocker("")

    fun refusal() = WebResourceResponse("text/plain", "utf-8", 403, "Blocked", emptyMap(), ByteArrayInputStream(ByteArray(0)))

    /** Requests a site's background script makes come from no page. */
    fun watchWorkers() = ServiceWorkerController.getInstance().run {
        serviceWorkerWebSettings.allowFileAccess = false
        serviceWorkerWebSettings.allowContentAccess = false
        setServiceWorkerClient(object : ServiceWorkerClient() {
            override fun shouldInterceptRequest(request: WebResourceRequest) = if (blocking && blocker.blocks(request.url.toString())) refusal() else null
        })
    }
}
