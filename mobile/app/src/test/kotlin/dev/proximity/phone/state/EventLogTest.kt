package dev.proximity.phone.state

import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

class EventLogTest {
    @Test
    fun tailKeepsOnlyWholeLines() {
        val file = File.createTempFile("events", null).apply { deleteOnExit() }
        file.writeText("one\ntwo\nthree\n")
        assertEquals("one\ntwo\nthree\n", readTail(file, 100))
        assertEquals("three\n", readTail(file, 8))
        assertEquals("two\nthree\n", readTail(file, 10))
        assertEquals("", readTail(File(file.path + ".missing"), 10))
    }
}
