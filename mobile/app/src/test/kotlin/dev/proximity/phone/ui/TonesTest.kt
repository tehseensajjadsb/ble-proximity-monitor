package dev.proximity.phone.ui

import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.state.DeviceStatus
import org.junit.Assert.assertEquals
import org.junit.Test

class TonesTest {
    @Test
    fun everyStatusHasItsOwnTone() {
        assertEquals(Tone.GOOD, statusTone(DeviceStatus.ACTIVE))
        assertEquals(DeviceStatus.entries.size, DeviceStatus.entries.map(::statusTone).toSet().size)
    }

    @Test
    fun onlyAdvertisingIsGreen() {
        assertEquals(listOf(BroadcastState.ON), BroadcastState.entries.filter { broadcastTone(it) == Tone.GOOD })
    }
}
