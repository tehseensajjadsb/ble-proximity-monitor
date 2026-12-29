package dev.proximity.phone.state

import android.content.Context
import java.io.FileNotFoundException
import java.io.IOException
import java.security.SecureRandom
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONException

/** Loads and saves state.json. One instance per process. */
class StateStore(private val file: StateFile) {
    private val mutableState = MutableStateFlow(load())
    val state: StateFlow<StoredState> = mutableState.asStateFlow()

    /**
     * Saves before publishing, so nothing is shown that would be lost if the process died.
     * Returns false, and changes nothing, if it could not be saved.
     */
    @Synchronized
    fun update(change: (StoredState) -> StoredState): Boolean {
        val next = change(mutableState.value)
        if (next == mutableState.value) return true
        if (!save(next)) return false
        mutableState.value = next
        return true
    }

    /**
     * Only a missing or corrupt file starts afresh. Any other read error is thrown, because
     * carrying on would overwrite a registration that may well be intact.
     */
    private fun load(): StoredState {
        try {
            return StoredState.fromJson(file.read().decodeToString())
        } catch (_: FileNotFoundException) {
            // First launch.
        } catch (_: JSONException) {
            // Corrupt. The phone has to be registered again.
        } catch (_: NoSuchElementException) {
            // An unknown status, so also corrupt.
        }
        val bytes = ByteArray(4).also { SecureRandom().nextBytes(it) }
        return StoredState(instanceId = bytes.joinToString("") { "%02x".format(it) }).also { save(it) }
    }

    private fun save(state: StoredState): Boolean = try {
        file.write(state.toJson().encodeToByteArray())
        true
    } catch (_: IOException) {
        false
    }

    companion object {
        @Volatile
        private var instance: StateStore? = null

        /** Null if the saved state cannot be read just now. The next call tries again. */
        fun get(context: Context): StateStore? = instance ?: synchronized(this) {
            instance ?: try {
                StateStore(AtomicStateFile(context.applicationContext.noBackupFilesDir))
                    .also { instance = it }
            } catch (_: IOException) {
                null
            }
        }
    }
}
