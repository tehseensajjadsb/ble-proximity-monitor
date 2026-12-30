package dev.proximity.phone.protocol

/** The form of a device ID: 6 bytes as lowercase hex. */
object IdentityFrame {
    private val DEVICE_ID = Regex("[0-9a-f]{12}")

    fun isDeviceId(value: String): Boolean = DEVICE_ID.matches(value)
}
