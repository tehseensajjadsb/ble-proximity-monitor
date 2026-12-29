package dev.proximity.phone.state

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
    fun toJson(): String = JSONObject()
        .put("instanceId", instanceId)
        .put("deviceId", deviceId ?: JSONObject.NULL)
        .put("status", status.key)
        .put("broadcastEnabled", broadcastEnabled)
        .put("registeredAt", registeredAt ?: JSONObject.NULL)
        .put("statusAt", statusAt ?: JSONObject.NULL)
        .toString()

    companion object {
        /** Throws if the text is not a state file this app wrote. */
        fun fromJson(text: String): StoredState {
            val json = JSONObject(text)
            fun optional(name: String) = if (json.isNull(name)) null else json.getString(name)
            val status = json.getString("status")
            return StoredState(
                instanceId = json.getString("instanceId"),
                deviceId = optional("deviceId"),
                status = Status.entries.first { it.key == status },
                broadcastEnabled = json.getBoolean("broadcastEnabled"),
                registeredAt = optional("registeredAt"),
                statusAt = optional("statusAt"),
            )
        }
    }
}
