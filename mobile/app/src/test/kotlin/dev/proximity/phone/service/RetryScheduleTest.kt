package dev.proximity.phone.service

import org.junit.Assert.assertEquals
import org.junit.Test

class RetryScheduleTest {
    @Test
    fun followsTheSpecAndResets() {
        val schedule = RetrySchedule { 0L }
        assertEquals(listOf(5L, 15L, 30L, 60L, 60L), List(5) { schedule.nextDelayMillis() / 1000 })
        schedule.reset()
        assertEquals(5_000L, schedule.nextDelayMillis())
    }

    @Test
    fun recoversOnlyAfterStayingOnAir() {
        var time = 0L
        val schedule = RetrySchedule { time }
        schedule.started()
        time += RetrySchedule.STABLE_MILLIS - 1
        assertEquals(false, schedule.hasRecovered())
        schedule.failed()
        time += RetrySchedule.STABLE_MILLIS
        assertEquals(false, schedule.hasRecovered())
        schedule.started()
        time += RetrySchedule.STABLE_MILLIS
        schedule.started() // A restart after a disconnect does not start the clock again.
        assertEquals(true, schedule.hasRecovered())
    }
}
