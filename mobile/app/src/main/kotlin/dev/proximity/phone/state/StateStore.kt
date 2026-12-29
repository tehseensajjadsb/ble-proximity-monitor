package dev.proximity.phone.state

import android.content.Context
import android.util.AtomicFile
import java.io.File
import java.io.FileNotFoundException
import java.security.SecureRandom
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Loads and saves state.json. One instance per process. */
class StateStore private constructor(directory: File) {
    private val file = AtomicFile(File(directory, "state.json"))
    private val mutableState = MutableStateFlow(load())
    val state: StateFlow<StoredState> = mutableState.asStateFlow()

    /** Saves before publishing, so nothing is shown that would be lost if the process died. */
    @Synchronized
    fun update(change: (StoredState) -> StoredState) {
        val next = change(mutableState.value)
        if (next == mutableState.value) return
        save(next)
        mutableState.value = next
    }

    private fun load(): StoredState {
        try {
            return StoredState.fromJson(file.readFully().decodeToString())
        } catch (_: FileNotFoundException) {
            // First launch.
        } catch (_: Exception) {
            // Unreadable file. Start again, which means registering again.
        }
        val bytes = ByteArray(4).also { SecureRandom().nextBytes(it) }
        return StoredState(instanceId = bytes.joinToString("") { "%02x".format(it) }).also(::save)
    }

    private fun save(state: StoredState) {
        val stream = file.startWrite()
        try {
            stream.write(state.toJson().encodeToByteArray())
            file.finishWrite(stream)
        } catch (e: Exception) {
            file.failWrite(stream)
            throw e
        }
    }

    companion object {
        @Volatile
        private var instance: StateStore? = null

        fun get(context: Context): StateStore = instance ?: synchronized(this) {
            instance ?: StateStore(context.applicationContext.noBackupFilesDir).also { instance = it }
        }
    }
}
