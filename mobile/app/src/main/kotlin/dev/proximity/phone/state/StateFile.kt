package dev.proximity.phone.state

import android.util.AtomicFile
import java.io.File

/** Where the state is kept. */
interface StateFile {
    /** Throws FileNotFoundException if nothing has been saved, or another IOException. */
    fun read(): ByteArray

    /** Throws IOException if the bytes could not be saved. */
    fun write(bytes: ByteArray)
}

class AtomicStateFile(directory: File) : StateFile {
    private val file = AtomicFile(File(directory, "state.json"))

    override fun read(): ByteArray = file.readFully()

    override fun write(bytes: ByteArray) {
        val stream = file.startWrite()
        try {
            stream.write(bytes)
            file.finishWrite(stream)
        } catch (e: java.io.IOException) {
            file.failWrite(stream)
            throw e
        }
    }
}
