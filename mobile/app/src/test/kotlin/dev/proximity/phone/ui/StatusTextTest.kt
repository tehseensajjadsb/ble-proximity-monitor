package dev.proximity.phone.ui

import dev.proximity.phone.R
import dev.proximity.phone.state.DeviceStatus
import java.io.File
import org.junit.Assert.assertEquals
import org.junit.Test

/** Acceptance test 6: the table in section 10, from status to the words in strings.xml. */
class StatusTextTest {
    private val strings = File(System.getProperty("projectDir")!!, "app/src/main/res/values/strings.xml")
        .readText()
        .let { xml -> Regex("<string name=\"(\\w+)\">([^<]*)</string>").findAll(xml) }
        .associate { it.groupValues[1] to it.groupValues[2] }
    private val names = R.string::class.java.fields.associate { it.getInt(null) to it.name }

    private fun text(id: Int) = strings[names[id]]

    @Test
    fun aRegisteredPhoneThatIsSilentDoesNotSayItIsBroadcasting() {
        assertEquals(
            "You\\'re registered, but your phone is not sending its signal right now.",
            text(statusMessage(DeviceStatus.ACTIVE, broadcasting = false)),
        )
    }

    @Test
    fun everyStatusHasItsTitleAndMessage() {
        val table = mapOf(
            DeviceStatus.UNREGISTERED to ("Not registered" to "Ask your administrator for a registration code, then scan it."),
            DeviceStatus.WAITING to ("Waiting for approval" to "Stay close to your administrator\\'s computer."),
            DeviceStatus.ACTIVE to ("Registered" to "You\\'re all set. Keep Bluetooth turned on."),
            DeviceStatus.REPLACED to ("No longer registered" to "This registration is no longer valid. Ask your administrator for a new code."),
        )
        assertEquals(DeviceStatus.entries.toSet(), table.keys)
        for ((status, expected) in table) {
            assertEquals(expected, text(statusTitle(status)) to text(statusMessage(status, broadcasting = true)))
        }
    }
}
