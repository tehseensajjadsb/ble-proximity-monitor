package dev.proximity.phone.state

import android.content.Context
import android.util.Log
import java.io.File

/** A small local log for hardware tests. It never holds other devices' names or addresses. */
object EventLog {
    private const val TAG = "proximity"
    private const val MAX_BYTES = 1_000_000L
    private const val TAIL_BYTES = 32_000L

    private fun file(context: Context) = File(context.noBackupFilesDir, "events.log")

    /** The newest lines first. Reads only the end of the file, which is enough for a screen. */
    @Synchronized
    fun newest(context: Context, count: Int): List<String> = try {
        java.io.RandomAccessFile(file(context), "r").use { log ->
            val start = (log.length() - TAIL_BYTES).coerceAtLeast(0)
            log.seek(start)
            val bytes = ByteArray((log.length() - start).toInt()).also { log.readFully(it) }
            val lines = String(bytes).lines().filter { it.isNotBlank() }
            // A read that starts inside the file most likely starts inside a line.
            (if (start > 0) lines.drop(1) else lines).takeLast(count).asReversed()
        }
    } catch (e: java.io.IOException) {
        emptyList()
    }

    @Synchronized
    fun add(context: Context, message: String) {
        Log.i(TAG, message)
        val log = file(context)
        try {
            if (log.length() > MAX_BYTES) log.renameTo(File(log.path + ".old"))
            log.appendText("${utcNow()} $message\n")
        } catch (e: java.io.IOException) {
            Log.w(TAG, "could not write the event log", e)
        }
    }
}
