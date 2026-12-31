package app.drift.browser

import android.Manifest.permission.ACCESS_COARSE_LOCATION
import android.Manifest.permission.ACCESS_FINE_LOCATION
import android.Manifest.permission.CAMERA
import android.Manifest.permission.RECORD_AUDIO
import android.app.AlertDialog
import android.app.Dialog
import android.content.pm.PackageManager.PERMISSION_GRANTED
import android.webkit.GeolocationPermissions
import android.webkit.JsPromptResult
import android.webkit.JsResult
import android.webkit.PermissionRequest

/** Questions: Drift's own, and those of sites that want the camera, microphone, location or protected video. */
class Asks(private val host: MainActivity) {
    private var open: Dialog? = null
    private var asking: PermissionRequest? = null
    private var phoneAnswer: (() -> Unit)? = null

    /** One question at a time. `no` also hears when it is only dismissed; `refuse` when it is answered with no. */
    fun ask(title: String, text: String, yes: String, no: String = "Cancel", refuse: () -> Unit = {}, dismissed: () -> Unit = {}, then: () -> Unit): Boolean {
        if (open?.isShowing == true || host.isFinishing) { dismissed(); return false }
        var answered = false
        val dialog = AlertDialog.Builder(host).setTitle(title).setMessage(text)
            .setPositiveButton(yes) { _, _ -> answered = true; then() }
            .setNegativeButton(no) { _, _ -> answered = true; refuse() }
            .setOnDismissListener { open = null; if (!answered) dismissed() }
            .show()
        open = dialog
        // A page chooses the moment it asks; a tap meant for the page may not be the answer.
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).run { isEnabled = false; postDelayed({ isEnabled = true }, 600) }
        return true
    }

    // ---------- What a page says ----------

    private var said: Dialog? = null

    /** An alert, confirm or prompt. From a page's second one on, the user can end them. */
    fun message(page: Page, from: String?, text: String?, result: JsResult, no: String?, value: String? = null) {
        if (!host.isFront(page) || page.quiet || said != null || host.isFinishing) return result.cancel()
        val field = value?.let { android.widget.EditText(host).apply { setText(it); isSingleLine = true } }
        var yes = false
        val box = AlertDialog.Builder(host).setTitle("${Address.tail(Address.host(from.orEmpty())).ifEmpty { "This page" }} says").setMessage(text.orEmpty().take(2000))
            .setPositiveButton("OK") { _, _ -> yes = true }
            .setOnDismissListener { said = null; if (!yes) result.cancel() else if (field != null) (result as JsPromptResult).confirm(field.text.toString()) else result.confirm() }
        if (no != null) box.setNegativeButton(no, null)
        if (++page.messages > 1) box.setNeutralButton("Stop messages") { _, _ -> page.quiet = true }
        if (field != null) box.setView(android.widget.FrameLayout(host).apply { setPadding(host.ui.dp(20), 0, host.ui.dp(20), 0); addView(field) })
        said = box.show()
    }

    /** A page with something unsaved. One the user has silenced can't hold him back. */
    fun leaving(page: Page, result: JsResult) {
        if (page.quiet) return result.confirm()
        if (!host.isFront(page) || said != null || host.isFinishing) { result.cancel(); return page.stop() }
        var yes = false
        said = AlertDialog.Builder(host).setTitle("Leave this page?").setMessage("What you typed on it may be lost.")
            .setPositiveButton("Leave") { _, _ -> yes = true }.setNegativeButton("Stay", null)
            .setOnDismissListener { said = null; if (yes) result.confirm() else { result.cancel(); page.stop() } }.show()
    }

    fun hush() { said?.dismiss() }

    // ---------- Sites ----------

    private val kinds = mapOf(
        PermissionRequest.RESOURCE_VIDEO_CAPTURE to "camera", PermissionRequest.RESOURCE_AUDIO_CAPTURE to "microphone",
        PermissionRequest.RESOURCE_PROTECTED_MEDIA_ID to "protected video",
    )
    private val needs = mapOf("camera" to listOf(CAMERA), "microphone" to listOf(RECORD_AUDIO), "location" to listOf(ACCESS_FINE_LOCATION, ACCESS_COARSE_LOCATION))

    fun permission(page: Page, request: PermissionRequest) {
        if (Fortress.ON) return request.deny()
        val wanted = request.resources.filter { it in kinds }
        site(page, request.origin.toString(), wanted.map { kinds.getValue(it) }, { asking = request }) { yes ->
            asking = null
            if (yes) request.grant(wanted.toTypedArray()) else request.deny()
        }
    }

    fun cancelled(request: PermissionRequest) { if (asking === request) { asking = null; open?.dismiss() } }

    fun location(page: Page, origin: String, answer: GeolocationPermissions.Callback) = if (Fortress.ON) answer.invoke(origin, false, false) else site(page, origin, listOf("location"), {}) { answer.invoke(origin, it, false) }

    private fun site(page: Page, from: String, what: List<String>, asked: () -> Unit, done: (Boolean) -> Unit) {
        val origin = Address.origin(from)
        val safe = origin != null && (origin.startsWith("https://") || Address.isLoopback(Address.host(origin)))
        if (origin == null || !safe || what.isEmpty() || !host.isFront(page)) return done(false)
        val before = what.map { if (page.tab.secret) null else host.store.allowed(origin, it) }
        if (false in before) return done(false)
        if (null !in before) return phone(what, done)
        val name = Address.host(origin)
        val inside = Address.host(page.tab.url).takeIf { it != name }?.let { " It is part of the page from $it." }.orEmpty()
        val detail = if ("protected video" in what) "To play protected video, a site gets a code that can recognise this phone." else if (page.tab.secret) "Your answer is not remembered, because this tab is private." else "Drift remembers your answer for this site. Settings can undo it."
        fun keep(yes: Boolean) = if (page.tab.secret) Unit else what.forEach { host.store.allow(origin, it, yes) }
        asked()
        ask("Let $name use your ${what.joinToString(" and ")}?", detail + inside, "Allow", "Don't allow", { keep(false); done(false) }, { done(false) }) { keep(true); phone(what, done) }
    }

    /** The phone has a say too. */
    private fun phone(what: List<String>, done: (Boolean) -> Unit) {
        fun has(p: String) = host.checkSelfPermission(p) == PERMISSION_GRANTED
        fun enough() = what.all { w -> needs[w].let { it == null || it.any(::has) } }
        if (enough()) return done(true)
        if (phoneAnswer != null) return done(false)
        phoneAnswer = { done(enough()) }
        host.requestPermissions(what.flatMap { needs[it].orEmpty() }.toTypedArray(), MainActivity.PERMISSIONS)
    }

    fun answered() { val then = phoneAnswer; phoneAnswer = null; then?.invoke() }

    fun close() { open?.dismiss(); hush() }
}
