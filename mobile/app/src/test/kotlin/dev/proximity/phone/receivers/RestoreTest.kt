package dev.proximity.phone.receivers

import dev.proximity.phone.state.StoredState
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class RestoreTest {
    private val unregistered = StoredState(instanceId = "0badf00d")
    private val registered = unregistered.registered("7f3c9a524b1e", "t")

    @Test
    fun restoresARegisteredPhone() = assertTrue(shouldRestore(registered))

    @Test
    fun doesNotRestoreAfterTheUserStopped() =
        assertFalse(shouldRestore(registered.copy(broadcastEnabled = false)))

    @Test
    fun alertsOnALostPermissionOnlyIfTheSystemWasRestoringASession() {
        assertTrue(shouldAlertLostPermission(restartedBySystem = true, registered))
        assertFalse(shouldAlertLostPermission(restartedBySystem = false, registered))
        assertFalse(shouldAlertLostPermission(true, registered.copy(broadcastEnabled = false)))
        assertFalse(shouldAlertLostPermission(true, unregistered))
        assertFalse(shouldAlertLostPermission(true, null))
    }

    @Test
    fun doesNotRestoreWithoutAnId() =
        assertFalse(shouldRestore(unregistered.copy(broadcastEnabled = true)))
}
