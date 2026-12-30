package dev.proximity.phone.protocol

import java.nio.ByteBuffer

enum class SignedMasterStatus(val code: Byte) {
    ACTIVE(0x01),
    REPLACED(0x03),
}

/** The 14-byte status of section 4.6. */
sealed interface SignedStatus {
    /** A genuine, new status. Save it and its counter, then answer with success. */
    data class Accepted(val status: SignedMasterStatus, val counter: Long) : SignedStatus

    /** A wrong tag, an old counter or an unknown value. Answer with success and do nothing. */
    data object Ignored : SignedStatus

    data class Rejected(val error: Int) : SignedStatus

    /** The key could not be used, so nothing is known about the write. The desktop should retry. */
    data object Unverifiable : SignedStatus

    companion object {
        private const val VERSION: Byte = 0x02
        private const val LENGTH = 14
        private const val SIGNED = 6
        private const val TAG_LENGTH = 8

        /** The error for a write of the wrong shape, which needs no key to judge. */
        fun shapeError(preparedWrite: Boolean, offset: Int, value: ByteArray): Int? = when {
            preparedWrite -> GattError.REQUEST_NOT_SUPPORTED
            offset != 0 -> GattError.INVALID_OFFSET
            value.size != LENGTH -> GattError.INVALID_ATTRIBUTE_LENGTH
            else -> null
        }

        /** [lastCounter] is the last one accepted under this key, or 0 if there is none. */
        fun evaluate(
            preparedWrite: Boolean,
            offset: Int,
            value: ByteArray,
            deviceId: String,
            statusKey: Hmac,
            lastCounter: Long,
        ): SignedStatus {
            shapeError(preparedWrite, offset, value)?.let { return Rejected(it) }
            val signed = ascii("proximity/2 status") + Frames.idBytes(deviceId) + value.copyOf(SIGNED)
            val expected = statusKey.sign(signed)?.copyOf(TAG_LENGTH) ?: return Unverifiable
            if (!sameBytes(value.copyOfRange(SIGNED, LENGTH), expected)) return Ignored
            if (value[0] != VERSION) return Ignored
            val status = SignedMasterStatus.entries.firstOrNull { it.code == value[1] } ?: return Ignored
            val counter = ByteBuffer.wrap(value, 2, 4).int.toLong() and 0xFFFF_FFFFL
            return if (counter > lastCounter) Accepted(status, counter) else Ignored
        }
    }
}
