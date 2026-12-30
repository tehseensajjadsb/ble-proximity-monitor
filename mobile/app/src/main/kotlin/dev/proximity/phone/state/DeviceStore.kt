package dev.proximity.phone.state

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

    /** The key for [deviceId]'s identity frames, current or pending. */
    fun identityKey(deviceId: String): Hmac? = slotOf(deviceId)?.let(keys::adv)

    /** A scanned code. Nothing saved changes, so failing from here on loses nothing. */
    @Synchronized
    fun scanned(deviceId: String, now: String): Boolean {
        require(IdentityFrame.isDeviceId(deviceId)) { "not a device ID" }
        val state = mutableState.value
        if (slotOf(deviceId) != null) return publish(state.copy(broadcastEnabled = true))
        mutableAttempt.value = Attempt(deviceId, now)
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
    fun exchanged(deviceId: String, derived: DeviceKeys): Boolean {
        val attempt = mutableAttempt.value?.takeIf { it.deviceId == deviceId } ?: return false
        val before = mutableState.value
        val slot = before.freeSlot
        if (!keys.put(slot, derived) || !publish(before.awaiting(Pending(deviceId, attempt.scannedAt, slot)))) {
            keys.delete(slot)
            return false
        }
        before.pending?.let { keys.delete(it.keySlot) }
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
     * A write to the status characteristic while [onAirId] is being broadcast, returning the
     * ATT result to answer with. It is checked against that ID's key and counter only.
     */
    @Synchronized
    fun receive(onAirId: String?, preparedWrite: Boolean, offset: Int, value: ByteArray, now: String): Int {
        SignedStatus.shapeError(preparedWrite, offset, value)?.let { return it }
        val state = mutableState.value
        val pending = state.pending?.takeIf { it.deviceId == onAirId }
        val id = pending?.deviceId ?: state.deviceId?.takeIf { it == onAirId } ?: return GattError.SUCCESS
        // The write is for an ID of ours, so a key fault must not look like delivery.
        val key = keys.status(pending?.keySlot ?: state.keySlot) ?: return GattError.UNLIKELY_ERROR
        val counter = pending?.statusCounter ?: state.statusCounter
        val result = SignedStatus.evaluate(preparedWrite, offset, value, id, key, counter)
        if (result == SignedStatus.Unverifiable) return GattError.UNLIKELY_ERROR
        if (result !is SignedStatus.Accepted) return GattError.SUCCESS
        return when {
            pending == null -> answer(publish(state.withStatus(result, now)))
            result.status == SignedMasterStatus.ACTIVE -> confirm(result.counter, now)
            // Only a later exchange or the user discards a pending registration.
            else -> answer(publish(state.copy(pending = pending.copy(statusCounter = result.counter))))
        }
    }

    private fun DeviceState.withStatus(result: SignedStatus.Accepted, now: String) = copy(
        status = when (result.status) {
            SignedMasterStatus.ACTIVE -> DeviceStatus.ACTIVE
            SignedMasterStatus.REPLACED -> DeviceStatus.REPLACED
        },
        statusAt = now,
        statusCounter = result.counter,
    )

    private fun confirm(counter: Long, now: String): Int {
        val old = mutableState.value.keySlot
        if (!publish(mutableState.value.confirmed(counter, now))) return GattError.UNLIKELY_ERROR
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
}
