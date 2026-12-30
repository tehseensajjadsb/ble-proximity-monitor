package dev.proximity.phone.ui

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class VisibilityTest {
    @Test
    fun theSamsungStepEndsWithTheBatteryExemption() {
        assertTrue(offersNeverSleeping(samsung = true, batteryOptimised = true))
        assertFalse(offersNeverSleeping(samsung = true, batteryOptimised = false))
        assertFalse(offersNeverSleeping(samsung = false, batteryOptimised = true))
    }

    @Test
    fun anUnfinishedExchangeShowsNoNumberAndCancelsWithoutAWarning() {
        assertEquals(Waiting(), waitingFor(attempting = true, pending = false, checkNumber = null))
        // An earlier number belongs to what is saved, not to the scan in progress.
        assertEquals(Waiting(), waitingFor(attempting = true, pending = true, checkNumber = "123456"))
    }

    @Test
    fun aShownNumberIsWarnedAboutBeforeCancelling() {
        assertEquals(
            Waiting(number = "123456", warnOnCancel = true),
            waitingFor(attempting = false, pending = true, checkNumber = "123456"),
        )
    }

    @Test
    fun aNumberForgottenWithTheProcessIsSaidToBeLost() {
        assertEquals(
            Waiting(numberLost = true, warnOnCancel = true),
            waitingFor(attempting = false, pending = true, checkNumber = null),
        )
    }
}
