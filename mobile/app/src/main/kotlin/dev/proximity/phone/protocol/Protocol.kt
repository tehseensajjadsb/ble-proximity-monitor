package dev.proximity.phone.protocol

import java.util.UUID

/** Constants from section 4.2 of the spec. Changing any of them is a protocol change. */
object Protocol {
    const val FRAME_PREFIX = "e707f56e"
    const val FRAME_VERSION_TYPE = "11"
    // Version 2. The version 1 constant above goes when the service moves to version 2.
    const val FRAME_TYPE_IDENTITY = "21"
    const val FRAME_TYPE_PAIRING = "22"
    val PAIR_CHARACTERISTIC_UUID: UUID = UUID.fromString("5a0c4c1e-7d0b-4c55-9d0e-3f1b6a2f8e47")
    val STATUS_SERVICE_UUID: UUID = UUID.fromString("bd849a75-c99f-4a29-93ce-c2c4a7da3490")
    val STATUS_CHARACTERISTIC_UUID: UUID = UUID.fromString("08c26f35-1c06-446c-b461-0c3fe8ad2e3c")
}
