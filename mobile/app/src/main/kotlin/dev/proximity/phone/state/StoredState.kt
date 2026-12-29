package dev.proximity.phone.state

import dev.proximity.phone.protocol.IdentityFrame
import dev.proximity.phone.protocol.MasterStatus
import java.time.Duration
import java.time.Instant
import java.util.UUID
import org.json.JSONException
import org.json.JSONObject

enum class Status(val key: String) {
    UNREGISTERED("unregistered"),
    WAITING("waiting"),
    ACTIVE("active"),
    CONFLICT("conflict"),
    REPLACED("replaced"),
}

/** The contents of state.json (section 6). Times are UTC, ISO 8601 with milliseconds. */
data class StoredState(
    val instanceId: String,
    val deviceId: String? = null,
    val status: Status = Status.UNREGISTERED,
    val broadcastEnabled: Boolean = false,
    val registeredAt: String? = null,
    val statusAt: String? = null,
) {
    /**
     * A scanned code, in any status. A new ID waits for the master to confirm it. The ID already
     * held keeps its status, because the master does not send one again.
     */
    fun registered(deviceId: String, now: String): StoredState {
        require(IdentityFrame.isDeviceId(deviceId)) { "not a device ID" }
        if (deviceId == this.deviceId) return copy(broadcastEnabled = true)
        return copy(
            deviceId = deviceId,
            status = Status.WAITING,
            broadcastEnabled = true,
            registeredAt = now,
            statusAt = null,
        )
    }

    /** False while the session on air belongs to an ID that is no longer the stored one. */
    fun acceptsStatusFor(onAirId: String?): Boolean = deviceId != null && deviceId == onAirId

    /** A status from the master, which is ignored while there is no ID (section 8). */
    fun withStatus(status: MasterStatus, now: String): StoredState {
        if (deviceId == null) return this
        val next = when (status) {
            MasterStatus.ACTIVE -> Status.ACTIVE
            MasterStatus.CONFLICT -> Status.CONFLICT
            MasterStatus.REPLACED -> Status.REPLACED
        }
        return copy(status = next, statusAt = now)
    }

    /** The identity frame to broadcast, or null before registration. */
    fun frame(): UUID? = deviceId?.let { IdentityFrame.encode(it, instanceId) }

    /** True once the master has had longer than its code is valid and has not confirmed. */
    fun isConfirmationOverdue(now: Instant): Boolean =
        status == Status.WAITING &&
            registeredAt != null &&
            Duration.between(Instant.parse(registeredAt), now) > CONFIRMATION_TIME

    fun toJson(): String = JSONObject()
        .put("instanceId", instanceId)
        .put("deviceId", deviceId ?: JSONObject.NULL)
        .put("status", status.key)
        .put("broadcastEnabled", broadcastEnabled)
        .put("registeredAt", registeredAt ?: JSONObject.NULL)
        .put("statusAt", statusAt ?: JSONObject.NULL)
        .toString()

    companion object {
        /** Section 7: the master's QR code is valid for 2 minutes. */
        private val CONFIRMATION_TIME: Duration = Duration.ofMinutes(2)

        /** Throws if the text is not a state file this app wrote. */
        fun fromJson(text: String): StoredState {
            val json = JSONObject(text)
            fun optional(name: String) = if (json.isNull(name)) null else json.getString(name)
            val status = json.getString("status")
            val instanceId = json.getString("instanceId")
            val deviceId = optional("deviceId")
            if (!IdentityFrame.isInstanceId(instanceId)) throw JSONException("bad instance ID")
            if (deviceId != null && !IdentityFrame.isDeviceId(deviceId)) throw JSONException("bad device ID")
            return StoredState(
                instanceId = instanceId,
                deviceId = deviceId,
                status = Status.entries.first { it.key == status },
                broadcastEnabled = json.getBoolean("broadcastEnabled"),
                registeredAt = optional("registeredAt"),
                statusAt = optional("statusAt"),
            )
        }
    }
}
