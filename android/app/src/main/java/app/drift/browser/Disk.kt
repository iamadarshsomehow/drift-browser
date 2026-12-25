package app.drift.browser

import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.file.Files
import java.nio.file.StandardCopyOption.ATOMIC_MOVE
import java.nio.file.StandardCopyOption.REPLACE_EXISTING
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** Small files, written whole or not at all, on a thread of their own. */
class Disk(private val dir: File) {
    private class Job(val text: () -> String, var tries: Int = 0)

    private val waiting = LinkedHashMap<String, Job>()
    private val refused = HashSet<String>()
    private val thread = Executors.newSingleThreadScheduledExecutor { Thread(it, "drift-disk").apply { isDaemon = true } }

    init { dir.mkdirs() }

    /** What `parse` makes of the file, or null when there is none. A file that can't be read is put aside, never written over. */
    fun <T> load(name: String, parse: (String) -> T): T? {
        val file = File(dir, name)
        if (!file.exists()) return null
        repeat(3) {
            val text = try { file.readText() } catch (_: IOException) { Thread.sleep(30); return@repeat }
            return try { parse(text) } catch (_: Exception) { aside(file); null }
        }
        aside(file)
        return null
    }

    private fun aside(file: File) {
        val kept = generateSequence(1) { it + 1 }.map { File(dir, file.name + ".unreadable" + if (it == 1) "" else "$it") }.first { !it.exists() }
        try { Files.move(file.toPath(), kept.toPath()) } catch (_: IOException) { synchronized(waiting) { refused += file.name } }
    }

    /** `text` runs on the saving thread, so it may only use things that no longer change. */
    fun save(name: String, soon: Long = 400, text: () -> String) {
        synchronized(waiting) { if (name in refused) return; waiting[name] = Job(text) }
        thread.schedule({ write(name) }, soon, TimeUnit.MILLISECONDS)
    }

    private fun write(name: String) {
        val job = synchronized(waiting) { waiting.remove(name) } ?: return
        val file = File(dir, name)
        val temp = File(dir, "$name.tmp")
        try {
            FileOutputStream(temp).use { it.write(job.text().toByteArray()); it.fd.sync() }
            Files.move(temp.toPath(), file.toPath(), ATOMIC_MOVE, REPLACE_EXISTING)
        } catch (_: IOException) {
            // Tried again a few times, unless something newer waits already.
            if (++job.tries < 5) {
                synchronized(waiting) { waiting.putIfAbsent(name, job) }
                thread.schedule({ write(name) }, 500, TimeUnit.MILLISECONDS)
            }
        }
    }

    /** Everything still waiting, now. Android may end the app right after it leaves the screen. */
    fun flush() {
        val all = thread.submit { synchronized(waiting) { waiting.keys.toList() }.forEach(::write) }
        try { all.get(2, TimeUnit.SECONDS) } catch (_: Exception) { }
    }
}
