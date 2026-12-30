package dev.proximity.phone.state

import android.content.Context
import dev.proximity.phone.protocol.DeviceKeys
import dev.proximity.phone.protocol.GattError
import dev.proximity.phone.protocol.Hmac
import dev.proximity.phone.protocol.IdentityFrame
import dev.proximity.phone.protocol.SignedMasterStatus
import dev.proximity.phone.protocol.SignedStatus
import java.io.FileNotFoundException
import java.io.IOException
import java.time.Instant
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import org.json.JSONException

/**
 * Version 2 of the stored state and its keys, one instance per process. The state file is the
 * authority: keys are stored before it names them, and deleted only after it no longer does.
 */
class DeviceStore(private val file: StateFile, private val keys: KeySlots) {
    private val mutableState = MutableStateFlow(load())
    val state: StateFlow<DeviceState> = mutableState.asStateFlow()

    private val mutableAttempt = MutableStateFlow<Attempt?>(null)

    /** A scan whose key exchange is not finished. It does not outlive the process. */
    val attempt: StateFlow<Attempt?> = mutableAttempt.asStateFlow()

    private val mutableCheckNumber = MutableStateFlow<String?>(null)

    /** The number of the last finished exchange, to be shown while its registration waits. */
    val checkNumber: StateFlow<String?> = mutableCheckNumber.asStateFlow()

    /** The key for [deviceId]'s identity frames, current or pending. */
    fun identityKey(deviceId: String): Hmac? = slotOf(deviceId)?.let(keys::adv)

    /** A scanned code. Nothing saved changes, so failing from here on loses nothing. */
    @Synchronized
    fun scanned(deviceId: String, secret: ByteArray, now: String): Boolean {
        require(IdentityFrame.isDeviceId(deviceId)) { "not a device ID" }
        val state = mutableState.value
        // The pending ID may be scanned again, to retry an exchange the desktop never finished.
        // Its saved keys stay until the new attempt has keys of its own.
        val held = state.deviceId == deviceId && state.pending?.deviceId != deviceId &&
            slotOf(deviceId) != null
        if (held) return publish(state.copy(broadcastEnabled = true))
        mutableAttempt.value = Attempt(deviceId, now, secret)
        return true
    }

    /** Drops an attempt that is 3 minutes old. A saved registration has no such limit. */
    @Synchronized
    fun expireAttempt(now: Instant) {
        val attempt = mutableAttempt.value ?: return
        if (!DeviceState.isRecent(attempt.scannedAt, now)) mutableAttempt.value = null
    }

    /**
     * Saves the attempt's ID and keys as pending, in place of an earlier pending one. Call this
     * before showing the check number; false means it must not be shown.
     */
    @Synchronized
    fun exchanged(deviceId: String, derived: DeviceKeys, checkNumber: String): Boolean {
        val attempt = mutableAttempt.value?.takeIf { it.deviceId == deviceId } ?: return false
        val before = mutableState.value
        val slot = before.freeSlot
        if (!keys.put(slot, derived) || !publish(before.awaiting(Pending(deviceId, attempt.scannedAt, slot)))) {
            keys.delete(slot)
            return false
        }
        before.pending?.let { keys.delete(it.keySlot) }
        mutableCheckNumber.value = checkNumber
        mutableAttempt.value = null
        return true
    }

    /**
     * The user's Cancel. An unfinished attempt goes first, leaving what is saved; otherwise the
     * pending registration goes.
     */
    @Synchronized
    fun cancel(): Boolean {
        if (mutableAttempt.value != null) {
            mutableAttempt.value = null
            return true
        }
        val pending = mutableState.value.pending ?: return true
        if (!publish(mutableState.value.cancelled())) return false
        keys.delete(pending.keySlot)
        return true
    }

    /**
     * A write to the status characteristic, returning the ATT result to answer with. It is
     * checked against every ID held, whichever one is on air: a status can arrive just after
     * the phone has changed over (section 4.6).
     */
    @Synchronized
    fun receive(preparedWrite: Boolean, offset: Int, value: ByteArray, now: String): Int {
        SignedStatus.shapeError(preparedWrite, offset, value)?.let { return it }
        val state = mutableState.value
        var unverified = false
        fun check(id: String, slot: KeySlot, counter: Long): SignedStatus.Accepted? {
            val result = keys.status(slot)
                ?.let { SignedStatus.evaluate(preparedWrite, offset, value, id, it, counter) }
            if (result == null || result == SignedStatus.Unverifiable) unverified = true
            return result as? SignedStatus.Accepted
        }
        state.pending?.let { pending ->
            check(pending.deviceId, pending.keySlot, pending.statusCounter)?.let {
                return settle(it.status.asDeviceStatus(), it.counter, now)
            }
        }
        state.deviceId?.let { id ->
            check(id, state.keySlot, state.statusCounter)?.let {
                val next = state.copy(status = it.status.asDeviceStatus(), statusAt = now, statusCounter = it.counter)
                return answer(publish(next))
            }
        }
        // The write may be for an ID of ours, so a key fault must not look like delivery.
        return if (unverified) GattError.UNLIKELY_ERROR else GattError.SUCCESS
    }

    private fun SignedMasterStatus.asDeviceStatus() = when (this) {
        SignedMasterStatus.ACTIVE -> DeviceStatus.ACTIVE
        SignedMasterStatus.REPLACED -> DeviceStatus.REPLACED
    }

    private fun settle(status: DeviceStatus, counter: Long, now: String): Int {
        val old = mutableState.value.keySlot
        if (!publish(mutableState.value.settled(status, counter, now))) return GattError.UNLIKELY_ERROR
        keys.delete(old)
        return GattError.SUCCESS
    }

    private fun slotOf(deviceId: String): KeySlot? {
        val state = mutableState.value
        return state.pending?.takeIf { it.deviceId == deviceId }?.keySlot
            ?: state.keySlot.takeIf { state.deviceId == deviceId && keys.status(it) != null }
    }

    private fun answer(saved: Boolean) = if (saved) GattError.SUCCESS else GattError.UNLIKELY_ERROR

    /** Saves before publishing. Returns false, and changes nothing, if it could not be saved. */
    private fun publish(next: DeviceState): Boolean {
        if (next == mutableState.value) return true
        if (!save(next)) return false
        mutableState.value = next
        return true
    }

    /**
     * Only a missing or corrupt file starts afresh; any other read error is thrown. A pending
     * ID stays even if its keys do not answer: the Keystore may only be failing for now, and
     * nothing but a later exchange or the user discards it.
     */
    private fun load(): DeviceState {
        val stored = try {
            file.read().decodeToString()
        } catch (_: FileNotFoundException) {
            null
        }
        val loaded = try {
            stored?.let(DeviceState::fromJson)
        } catch (_: JSONException) {
            null
        } catch (_: NoSuchElementException) {
            null
        } ?: DeviceState()
        // Also turns a version 1 file into version 2, once.
        if (loaded.toJson() != stored) save(loaded)
        return loaded
    }

    private fun save(state: DeviceState): Boolean = try {
        file.write(state.toJson().encodeToByteArray())
        true
    } catch (_: IOException) {
        false
    }

    companion object {
        @Volatile
        private var instance: DeviceStore? = null

        /** Null if the saved state cannot be read just now. The next call tries again. */
        fun get(context: Context): DeviceStore? = instance ?: synchronized(this) {
            instance ?: try {
                DeviceStore(AtomicStateFile(context.applicationContext.noBackupFilesDir), AndroidKeySlots())
                    .also { instance = it }
            } catch (_: IOException) {
                null
            }
        }
    }
}
