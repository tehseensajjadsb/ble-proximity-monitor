package dev.proximity.phone.protocol

import org.junit.Assert.assertEquals
import org.junit.Test

class StatusWriteTest {
    private fun evaluate(vararg bytes: Int, prepared: Boolean = false, offset: Int = 0) =
        StatusWrite.evaluate(prepared, offset, ByteArray(bytes.size) { bytes[it].toByte() })

    @Test
    fun acceptsTheThreeStatuses() {
        assertEquals(StatusWrite.Accepted(MasterStatus.ACTIVE), evaluate(1, 1))
        assertEquals(StatusWrite.Accepted(MasterStatus.CONFLICT), evaluate(1, 2))
        assertEquals(StatusWrite.Accepted(MasterStatus.REPLACED), evaluate(1, 3))
    }

    @Test
    fun ignoresUnknownVersionOrStatus() {
        assertEquals(StatusWrite.Ignored, evaluate(2, 1))
        assertEquals(StatusWrite.Ignored, evaluate(1, 0))
        assertEquals(StatusWrite.Ignored, evaluate(1, 4))
        assertEquals(StatusWrite.Ignored, evaluate(1, 0xFF))
    }

    @Test
    fun rejectsWrongLength() {
        val error = StatusWrite.Rejected(0x0D)
        assertEquals(error, evaluate())
        assertEquals(error, evaluate(1))
        assertEquals(error, evaluate(1, 1, 0))
    }

    @Test
    fun rejectsPreparedWritesAndOffsets() {
        assertEquals(StatusWrite.Rejected(0x06), evaluate(1, 1, prepared = true))
        assertEquals(StatusWrite.Rejected(0x07), evaluate(1, 1, offset = 1))
    }
}
