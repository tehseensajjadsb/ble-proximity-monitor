package dev.proximity.phone.service

import org.junit.Assert.assertEquals
import org.junit.Test

class RetryScheduleTest {
    @Test
    fun followsTheSpecAndResets() {
        val schedule = RetrySchedule()
        assertEquals(listOf(5L, 15L, 30L, 60L, 60L), List(5) { schedule.nextDelayMillis() / 1000 })
        schedule.reset()
        assertEquals(5_000L, schedule.nextDelayMillis())
    }
}
