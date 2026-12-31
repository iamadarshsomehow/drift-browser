package app.drift.browser

import android.app.Application

/**
 * Android's web engine tells every site the name of the app it is in, with every picture and every link (X-Requested-With). There is
 * no switch for that. It asks for the name once, as it starts, and is told the one that is the same on every phone: Android's own.
 */
class FortressApp : Application() {
    override fun onCreate() { super.onCreate(); Fortress.starting = { starting = it } }

    override fun getPackageName(): String {
        val real = super.getPackageName()
        if (!starting) return real
        // Whoever asks comes right after this in the row of callers, past the wrappers around it.
        val asker = Throwable().stackTrace.drop(1).firstOrNull { !it.className.startsWith("android.content.") && it.className != javaClass.name } ?: return real
        return if (OURS.any { asker.className.startsWith(it) }) real else "android"
    }

    companion object {
        /** While the engine starts. */
        @Volatile private var starting = false
        private val OURS = listOf("app.drift.", "android.", "androidx.", "com.android.internal.", "java.", "kotlin.", "dalvik.")
    }
}
