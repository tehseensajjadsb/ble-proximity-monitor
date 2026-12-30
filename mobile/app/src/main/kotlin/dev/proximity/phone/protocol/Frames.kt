package dev.proximity.phone.protocol

import java.nio.ByteBuffer
import java.util.UUID

/** The two 16-byte frames of section 4.3, each carried as one 128-bit service UUID. */
object Frames {
    const val SLOT_SECONDS = 900L
    private const val CODE_LENGTH = 5

    fun slot(unixSeconds: Long): Long = Math.floorDiv(unixSeconds, SLOT_SECONDS)

    /** Null if the key cannot be used just now. */
    fun identity(deviceId: String, adv: Hmac, slot: Long): UUID? {
        require(slot in 0..0xFFFF_FFFFL) { "the slot does not fit in 4 bytes" }
        val slotBytes = ByteBuffer.allocate(4).putInt(slot.toInt()).array()
        val code = adv.sign(ascii("proximity/2 adv") + idBytes(deviceId) + slotBytes) ?: return null
        return frame(Protocol.FRAME_TYPE_IDENTITY, deviceId, code)
    }

    fun pairing(deviceId: String, commit: ByteArray): UUID =
        frame(Protocol.FRAME_TYPE_PAIRING, deviceId, commit)

    /** The 6 raw bytes of a device ID. */
    internal fun idBytes(deviceId: String): ByteArray {
        require(IdentityFrame.isDeviceId(deviceId)) { "device ID must be 12 lowercase hex characters" }
        return hexBytes(deviceId)
    }

    /** Byte 0 of the frame is the first pair of hex digits in the UUID's text form. */
    private fun frame(type: String, deviceId: String, tail: ByteArray): UUID {
        val bytes = hexBytes(Protocol.FRAME_PREFIX + type) + idBytes(deviceId) + tail.copyOf(CODE_LENGTH)
        return ByteBuffer.wrap(bytes).let { UUID(it.long, it.long) }
    }
}
