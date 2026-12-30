package dev.proximity.phone.receivers

import dev.proximity.phone.state.DeviceState
import dev.proximity.phone.state.KeySlot
import dev.proximity.phone.state.Pending
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RestoreTest {
    private val none = DeviceState()
    private val registered = DeviceState(deviceId = "7f3c9a524b1e", broadcastEnabled = true)

    @Test
    fun restoresARegisteredPhone() = assertTrue(shouldRestore(registered))

    @Test
    fun restoresAFirstRegistrationThatIsStillWaiting() = assertTrue(
        shouldRestore(none.awaiting(Pending("7f3c9a524b1e", "2026-12-30T10:00:00.000Z", KeySlot.B))),
    )

    /** A version 1 registration has no keys, and must not be broadcast. */
    @Test
    fun doesNotRestoreWhatIsNotToBeBroadcast() =
        assertFalse(shouldRestore(registered.copy(broadcastEnabled = false)))

    @Test
    fun alertsOnALostPermissionOnlyIfTheSystemWasRestoringASession() {
        assertTrue(shouldAlertLostPermission(restartedBySystem = true, registered))
        assertFalse(shouldAlertLostPermission(restartedBySystem = false, registered))
        assertFalse(shouldAlertLostPermission(true, none))
        assertFalse(shouldAlertLostPermission(true, null))
    }

    @Test
    fun doesNotRestoreWithoutAnId() = assertFalse(shouldRestore(none.copy(broadcastEnabled = true)))
}
