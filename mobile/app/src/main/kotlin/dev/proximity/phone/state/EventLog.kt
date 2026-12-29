package dev.proximity.phone.state

import android.content.Context
import android.util.Log
import java.io.File
import java.io.RandomAccessFile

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

    /** The newest [maxBytes] of the log, without reading the rest. */
    @Synchronized
    fun tail(context: Context, maxBytes: Int): String = readTail(file(context), maxBytes)
}

/** The log is ASCII, so cutting at a byte offset is safe. A cut first line is dropped. */
fun readTail(file: File, maxBytes: Int): String {
    if (!file.exists()) return ""
    RandomAccessFile(file, "r").use { input ->
        val start = maxOf(0L, input.length() - maxBytes)
        // One byte earlier shows whether the cut fell on a line boundary.
        input.seek(maxOf(0L, start - 1))
        val bytes = ByteArray((input.length() - input.filePointer).toInt())
        input.readFully(bytes)
        val text = bytes.decodeToString()
        return if (start == 0L) text else text.substringAfter('\n', "")
    }
}
