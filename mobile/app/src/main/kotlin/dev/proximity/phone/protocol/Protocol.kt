package dev.proximity.phone.protocol

import java.util.UUID

/** Constants from section 4.2 of the spec. Changing any of them is a protocol change. */
object Protocol {
    const val FRAME_PREFIX = "e707f56e"
    const val FRAME_VERSION_TYPE = "11"
    val STATUS_SERVICE_UUID: UUID = UUID.fromString("bd849a75-c99f-4a29-93ce-c2c4a7da3490")
    val STATUS_CHARACTERISTIC_UUID: UUID = UUID.fromString("08c26f35-1c06-446c-b461-0c3fe8ad2e3c")
}
