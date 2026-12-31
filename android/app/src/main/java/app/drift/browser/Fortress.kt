package app.drift.browser

import java.util.concurrent.ConcurrentHashMap

/** What makes Drift Fortress another browser than Drift; see src/fortress.rs, which says the same for computers. */
object Fortress {
    val ON = BuildConfig.FORTRESS
    val NAME = if (ON) "Drift Fortress" else "Drift"

    /** Settings that are what Fortress is for, so nothing changes them. */
    private val fixed = mapOf<String, Any>("shield" to true, "sites.keep" to false, "privacy.clickIDs" to true, "privacy.gpc" to true, "privacy.httpsFirst" to true, "start.fresh" to true, "search.suggest" to false)
    fun fixed(key: String): Any? = if (ON) fixed[key] else null

    /** Sites that may run scripts, until Fortress closes. The engine's own threads read it too. */
    private val trusted: MutableSet<String> = ConcurrentHashMap.newKeySet()
    /** The name a site goes by, with or without www. What is under it, or beside it, may be somebody else's. */
    fun site(host: String) = host.removePrefix("www.")
    /** Never without the script that answers for the phone, which an old engine can't run in time. */
    fun trusts(host: String) = !ON || Page.SCRIPTS && site(host) in trusted
    /** Turns a site's scripts on, or off; says which. */
    fun turn(host: String): Boolean {
        val on = !trusts(host)
        if (on) trusted += site(host) else trusted -= site(host)
        return on
    }
    /** Set by the app of this edition: called around the start of the engine. */
    var starting: (Boolean) -> Unit = {}

    /** Drift itself opens no plain http, except from this phone. */
    fun refuses(url: String) = ON && Address.split(url)?.first == "http" && !Address.isLoopback(Address.host(url))

    /** Files that can do something by themselves when opened. */
    private val kinds = setOf("apk", "apks", "xapk", "apkm", "aab", "jar", "dex", "sh", "exe", "msi", "bat", "cmd", "ps1", "vbs", "js", "scr", "lnk", "html", "htm", "xhtml", "svg", "mht", "mhtml", "docm", "xlsm", "pptm")
    fun risky(name: String) = name.trimEnd('.', ' ').substringAfterLast('.', "").lowercase() in kinds

    /**
     * Stops a page before its first script when its site may have none. The engine asks nobody when an allowed site sends a form on to
     * another one, so that page comes with scripts on; `Page.arrived` then turns them off and asks for it again.
     */
    fun guard() = "(sites=>{const at=location;if(top===self&&/^https?:$/.test(at.protocol)&&!sites.includes(at.hostname.replace(/^www\\./,'')))stop()})(" + org.json.JSONArray(trusted.toList()) + ")"

    /** Runs before each page's own scripts. What it says is the same on every phone. */
    fun shield(js: String) = js.trimEnd() + """({"cores":8,"touch":5,"screen":[412,915],"bar":0,"ratio":2.625,"platform":"Linux armv81"});"""
}
