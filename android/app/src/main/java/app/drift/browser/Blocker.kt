package app.drift.browser

/** Refuses requests to the domains in assets/blocked.txt. It knows whole domains only: no patterns, no page styling. */
class Blocker(list: String) {
    val domains: Set<String> = list.lineSequence().map { it.substringBefore('#').trim() }.filter { it.isNotEmpty() }.toHashSet()

    private fun entry(host: String): String? {
        var name = host.removeSuffix(".")
        while (true) {
            if (name in domains) return name
            val dot = name.indexOf('.')
            if (dot < 0) return null
            name = name.substring(dot + 1)
        }
    }

    /** `pages`: hosts of the page in front and of the one on its way. A company's own site still works when you go there. */
    fun blocks(url: String, vararg pages: String): Boolean {
        val found = entry(Address.host(url)) ?: return false
        return pages.none { it == found || it.endsWith(".$found") }
    }
}

/** What happens to an address a page wants to go to. */
enum class Step { LOAD, ASK, REFUSE;
    companion object {
        // Never handed to other apps: they reach files, scripts or the engine itself.
        private val NEVER = setOf("file", "content", "javascript", "filesystem", "android-app", "android.resource", "chrome", "chrome-extension", "chrome-error", "devtools", "view-source", "jar", "resource", "ws", "wss", "ftp", "about", "data", "blob", "cid")

        fun of(url: String, mainFrame: Boolean, tapped: Boolean, front: Boolean): Step {
            val scheme = Address.split(url)?.first ?: return REFUSE
            return when {
                scheme == "http" || scheme == "https" -> if (Address.isWeb(url)) LOAD else REFUSE
                url == "about:blank" || !mainFrame && scheme in setOf("about", "data", "blob") -> LOAD
                scheme in NEVER -> REFUSE
                else -> if (tapped && front) ASK else REFUSE
            }
        }

        fun mayLeave(scheme: String?) = scheme == null || scheme.lowercase() !in NEVER
    }
}
