package dev.proximity.phone.ui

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
}
