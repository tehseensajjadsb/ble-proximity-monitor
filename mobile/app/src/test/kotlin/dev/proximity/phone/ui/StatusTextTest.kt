package dev.proximity.phone.ui

import dev.proximity.phone.R
import dev.proximity.phone.state.Status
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
            "This phone is registered, but is not broadcasting now.",
            text(statusMessage(Status.ACTIVE, broadcasting = false)),
        )
    }

    @Test
    fun everyStatusHasItsTitleAndMessage() {
        val table = mapOf(
            Status.UNREGISTERED to ("Not registered" to "Scan the code shown on your laptop."),
            Status.WAITING to ("Waiting for confirmation" to "Keep the phone near the laptop."),
            Status.ACTIVE to ("Registered" to "Broadcasting to nearby %1\$ss."),
            Status.CONFLICT to (
                "Blocked: duplicate ID" to
                    "Another phone is using this ID. Neither is being logged. " +
                    "Ask the operator to register this phone again."
                ),
            Status.REPLACED to ("No longer registered" to "This ID has been retired. Scan a new code to continue."),
        )
        assertEquals(Status.entries.toSet(), table.keys)
        for ((status, expected) in table) {
            assertEquals(expected, text(statusTitle(status)) to text(statusMessage(status, broadcasting = true)))
        }
    }
}
