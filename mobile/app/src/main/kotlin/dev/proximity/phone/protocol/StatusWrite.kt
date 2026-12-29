package dev.proximity.phone.protocol

/** The statuses the master can send (section 4.5). */
enum class MasterStatus(val code: Byte) {
    ACTIVE(0x01),
    CONFLICT(0x02),
    REPLACED(0x03),
}

/** ATT error codes used when answering a request. */
object GattError {
    const val SUCCESS = 0x00
    const val READ_NOT_PERMITTED = 0x02
    const val WRITE_NOT_PERMITTED = 0x03
    const val REQUEST_NOT_SUPPORTED = 0x06
    const val INVALID_OFFSET = 0x07
    const val INVALID_ATTRIBUTE_LENGTH = 0x0D
    const val UNLIKELY_ERROR = 0x0E
}

sealed interface StatusWrite {
    /** A valid status. Answer with success and apply it. */
    data class Accepted(val status: MasterStatus) : StatusWrite

    /** Unknown version or status. Answer with success and do nothing. */
    data object Ignored : StatusWrite

    data class Rejected(val error: Int) : StatusWrite

    companion object {
        private const val VERSION: Byte = 0x01
        private const val LENGTH = 2

        fun evaluate(preparedWrite: Boolean, offset: Int, value: ByteArray): StatusWrite {
            if (preparedWrite) return Rejected(GattError.REQUEST_NOT_SUPPORTED)
            if (offset != 0) return Rejected(GattError.INVALID_OFFSET)
            if (value.size != LENGTH) return Rejected(GattError.INVALID_ATTRIBUTE_LENGTH)
            if (value[0] != VERSION) return Ignored
            val status = MasterStatus.entries.firstOrNull { it.code == value[1] }
            return if (status == null) Ignored else Accepted(status)
        }
    }
}
