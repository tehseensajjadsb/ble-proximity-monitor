package dev.proximity.phone.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Test

class IdentityFrameTest {
    private fun frame(deviceId: String, instanceId: String) =
        IdentityFrame.encode(deviceId, instanceId).toString()

    @Test
    fun vector1() = assertEquals("e707f56e-117f-3c9a-524b-1ea1b2c3d400", frame("7f3c9a524b1e", "a1b2c3d4"))

    @Test
    fun vector2() = assertEquals("e707f56e-117f-3c9a-524b-1e0badf00d00", frame("7f3c9a524b1e", "0badf00d"))

    @Test
    fun vector3() = assertEquals("e707f56e-1100-0000-0000-01ffffffff00", frame("000000000001", "ffffffff"))

    @Test
    fun rejectsMalformedIds() {
        for ((device, instance) in listOf(
            "7F3C9A524B1E" to "a1b2c3d4",
            "7f3c9a524b1" to "a1b2c3d4",
            "7f3c9a524b1e" to "a1b2c3",
            "7f3c9a524b1g" to "a1b2c3d4",
        )) {
            assertThrows(IllegalArgumentException::class.java) { frame(device, instance) }
        }
    }
}
