package dev.proximity.phone.state

import android.content.Context
import android.util.Log
import java.io.File

/** A small local log for hardware tests. It never holds other devices' names or addresses. */
object EventLog {
    private const val TAG = "proximity"
    private const val MAX_BYTES = 1_000_000L

    private fun file(context: Context) = File(context.noBackupFilesDir, "events.log")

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

    @Synchronized
    fun read(context: Context): String = file(context).takeIf { it.exists() }?.readText().orEmpty()
}
