package dev.proximity.phone.protocol

import java.util.UUID

/** The 16-byte identity frame of section 4.3, carried as one 128-bit service UUID. */
object IdentityFrame {
    private val DEVICE_ID = Regex("[0-9a-f]{12}")
    private val INSTANCE_ID = Regex("[0-9a-f]{8}")
    private const val FLAGS = "00"

    /** Byte 0 of the frame is the first pair of hex digits in the UUID's text form. */
    fun encode(deviceId: String, instanceId: String): UUID {
        require(DEVICE_ID.matches(deviceId)) { "device ID must be 12 lowercase hex characters" }
        require(INSTANCE_ID.matches(instanceId)) { "instance ID must be 8 lowercase hex characters" }
        val hex = Protocol.FRAME_PREFIX + Protocol.FRAME_VERSION_TYPE + deviceId + instanceId + FLAGS
        return UUID.fromString(
            "${hex.substring(0, 8)}-${hex.substring(8, 12)}-${hex.substring(12, 16)}-" +
                "${hex.substring(16, 20)}-${hex.substring(20)}",
        )
    }
}
