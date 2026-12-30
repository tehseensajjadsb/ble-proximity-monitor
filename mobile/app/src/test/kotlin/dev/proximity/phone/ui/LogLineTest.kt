package dev.proximity.phone.ui

import java.time.ZoneOffset
import org.junit.Assert.assertEquals
import org.junit.Test

class LogLineTest {
    @Test
    fun showsTheStoredUtcTimeInLocalTime() = assertEquals(
        "2026-12-30 10:47:08  advertising started",
        logLine("2026-12-30T05:47:08.337Z advertising started", ZoneOffset.ofHours(5)),
    )

    @Test
    fun keepsALineWithoutATime() = assertEquals("half a line", logLine("half a line", ZoneOffset.UTC))
}
