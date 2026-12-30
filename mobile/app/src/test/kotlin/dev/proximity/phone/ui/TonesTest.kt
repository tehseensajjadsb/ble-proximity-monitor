package dev.proximity.phone.ui

import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.state.Status
import org.junit.Assert.assertEquals
import org.junit.Test

class TonesTest {
    @Test
    fun everyStatusHasItsOwnTone() {
        assertEquals(Tone.GOOD, statusTone(Status.ACTIVE))
        assertEquals(Status.entries.size, Status.entries.map(::statusTone).toSet().size)
    }

    @Test
    fun onlyAdvertisingIsGreen() {
        assertEquals(listOf(BroadcastState.ON), BroadcastState.entries.filter { broadcastTone(it) == Tone.GOOD })
    }
}
