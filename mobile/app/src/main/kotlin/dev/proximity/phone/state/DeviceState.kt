package dev.proximity.phone.state

import dev.proximity.phone.protocol.IdentityFrame
import java.time.Duration
import java.time.Instant
import org.json.JSONException
import org.json.JSONObject

/** The statuses of protocol version 2. */
enum class DeviceStatus(val key: String) {
    UNREGISTERED("unregistered"),
    WAITING("waiting"),
    ACTIVE("active"),
    REPLACED("replaced"),
}

/**
 * Which set of keys in the Keystore is meant. There are three, so that the keys of a new
 * exchange never overwrite any that the state file still names.
 */
enum class KeySlot(val key: String) {
    A("a"),
    B("b"),
    C("c"),
}

/**
 * A registration whose check number has been shown but which the desktop has not confirmed.
 * Until then an attempt is only in memory, as an [Attempt].
 */
data class Pending(
    val deviceId: String,
    val scannedAt: String,
    val keySlot: KeySlot,
    val statusCounter: Long = 0,
)

/** A scanned code whose key exchange is not finished. Never stored: [secret] is the code's S. */
class Attempt(val deviceId: String, val scannedAt: String, val secret: ByteArray)

/**
 * The contents of state.json in version 2 (section 6). [status], [statusCounter] and [keySlot]
 * belong to [deviceId], and a pending registration leaves them as they are. Times are UTC, ISO
 * 8601 with milliseconds.
 */
data class DeviceState(
    val deviceId: String? = null,
    val status: DeviceStatus = DeviceStatus.UNREGISTERED,
    val broadcastEnabled: Boolean = false,
    val registeredAt: String? = null,
    val statusAt: String? = null,
    val statusCounter: Long = 0,
    val pending: Pending? = null,
    val keySlot: KeySlot = KeySlot.A,
) {
    /** A slot that neither the current ID nor a pending one is using. */
    val freeSlot: KeySlot
        get() = KeySlot.entries.first { it != keySlot && it != pending?.keySlot }

    /** The ID to send identity frames for, or null if there is none (section 4.5). */
    fun onAir(now: Instant): String? {
        val next = pending ?: return deviceId
        val newFirst = deviceId == null || status == DeviceStatus.REPLACED || isRecent(next.scannedAt, now)
        return if (newFirst) next.deviceId else deviceId
    }

    /** What the screen says. A registration being waited for covers the current ID's status. */
    fun shownStatus(attempt: Attempt?, now: Instant): DeviceStatus {
        if (attempt != null) return DeviceStatus.WAITING
        val next = pending ?: return status
        // Section 7: a retired old ID stops being covered once the new one is late.
        val retired = status == DeviceStatus.REPLACED && !isRecent(next.scannedAt, now)
        return if (retired) status else DeviceStatus.WAITING
    }

    /** The check number of [next] has been shown, and its keys are stored. */
    fun awaiting(next: Pending): DeviceState = copy(pending = next, broadcastEnabled = true)

    fun cancelled(): DeviceState = copy(pending = null)

    /**
     * The pending ID replaces the current one, on a signed status under its own keys: `active`,
     * or `replaced` if the desktop has already retired it.
     */
    fun settled(result: DeviceStatus, counter: Long, now: String): DeviceState {
        val next = pending ?: return this
        return copy(
            deviceId = next.deviceId,
            status = result,
            registeredAt = next.scannedAt,
            statusAt = now,
            statusCounter = counter,
            pending = null,
            keySlot = next.keySlot,
        )
    }

    fun toJson(): String = JSONObject()
        .put("deviceId", deviceId ?: JSONObject.NULL)
        .put("status", status.key)
        .put("broadcastEnabled", broadcastEnabled)
        .put("registeredAt", registeredAt ?: JSONObject.NULL)
        .put("statusAt", statusAt ?: JSONObject.NULL)
        .put("statusCounter", statusCounter)
        .put(
            "pending",
            pending?.let {
                JSONObject()
                    .put("deviceId", it.deviceId)
                    .put("scannedAt", it.scannedAt)
                    .put("statusCounter", it.statusCounter)
                    .put("keys", it.keySlot.key)
            } ?: JSONObject.NULL,
        )
        .put("keys", keySlot.key)
        .toString()

    companion object {
        private val CODE_TIME: Duration = Duration.ofMinutes(2)
        const val ATTEMPT_MILLIS = 3 * 60_000L
        private val ATTEMPT_TIME: Duration = Duration.ofMillis(ATTEMPT_MILLIS)

        // Either direction, so that a clock set back cannot keep a scan young.
        private fun age(scannedAt: String, now: Instant) =
            Duration.between(Instant.parse(scannedAt), now).abs()

        /** Under 3 minutes: an attempt is still alive, and a new ID goes on air first. */
        fun isRecent(scannedAt: String, now: Instant) = age(scannedAt, now) < ATTEMPT_TIME

        /** True once the desktop's code has run out and it has not confirmed. */
        fun isConfirmationOverdue(scannedAt: String, now: Instant) = age(scannedAt, now) > CODE_TIME

        /**
         * Throws if the text is not a state file this app wrote. A version 1 file, which has an
         * instance ID, keeps only its device ID, as replaced and not broadcasting.
         */
        fun fromJson(text: String): DeviceState {
            val json = JSONObject(text)
            fun JSONObject.optional(name: String) = if (isNull(name)) null else getString(name)
            fun checked(id: String) = id.also {
                if (!IdentityFrame.isDeviceId(it)) throw JSONException("bad device ID")
            }
            val deviceId = json.optional("deviceId")?.let(::checked)
            if (json.has("instanceId")) {
                return if (deviceId == null) {
                    DeviceState()
                } else {
                    DeviceState(deviceId = deviceId, status = DeviceStatus.REPLACED)
                }
            }
            val status = json.getString("status")
            fun slot(of: JSONObject) = KeySlot.entries.first { it.key == of.getString("keys") }
            val pending = if (json.isNull("pending")) null else json.getJSONObject("pending")
            return DeviceState(
                deviceId = deviceId,
                status = DeviceStatus.entries.first { it.key == status },
                broadcastEnabled = json.getBoolean("broadcastEnabled"),
                registeredAt = json.optional("registeredAt"),
                statusAt = json.optional("statusAt"),
                statusCounter = json.getLong("statusCounter"),
                pending = pending?.let {
                    val scannedAt = it.getString("scannedAt")
                    if (runCatching { Instant.parse(scannedAt) }.isFailure) throw JSONException("bad time")
                    Pending(checked(it.getString("deviceId")), scannedAt, slot(it), it.getLong("statusCounter"))
                },
                keySlot = slot(json),
            )
        }
    }
}
