package dev.proximity.phone.state

import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Test

class StoredStateTest {
    @Test
    fun roundTripsThroughJson() {
        val full = StoredState(
            instanceId = "a1b2c3d4",
            deviceId = "7f3c9a524b1e",
            status = Status.CONFLICT,
            broadcastEnabled = true,
            registeredAt = "2026-12-29T17:48:00.000Z",
            statusAt = "2026-12-29T17:48:04.000Z",
        )
        assertEquals(full, StoredState.fromJson(full.toJson()))
        val empty = StoredState(instanceId = "0badf00d")
        assertEquals(empty, StoredState.fromJson(empty.toJson()))
    }

    @Test
    fun timesAlwaysHaveMilliseconds() {
        assertEquals("2026-12-29T17:48:00.000Z", utcNow(Instant.parse("2026-12-29T17:48:00Z")))
    }
}
