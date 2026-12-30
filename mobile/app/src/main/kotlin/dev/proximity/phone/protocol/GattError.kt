package dev.proximity.phone.protocol

/** The ATT result codes this app answers with. */
object GattError {
    const val SUCCESS = 0x00
    const val READ_NOT_PERMITTED = 0x02
    const val WRITE_NOT_PERMITTED = 0x03
    const val REQUEST_NOT_SUPPORTED = 0x06
    const val INVALID_OFFSET = 0x07
    const val INVALID_ATTRIBUTE_LENGTH = 0x0D
    const val UNLIKELY_ERROR = 0x0E
}
