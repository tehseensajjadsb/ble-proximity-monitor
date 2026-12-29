package dev.proximity.phone.receivers

import dev.proximity.phone.state.StoredState

/**
 * Section 8: broadcasting comes back after a reboot or update only if there is an ID and the
 * user has not stopped it.
 */
fun shouldRestore(state: StoredState): Boolean = state.broadcastEnabled && state.deviceId != null

/**
 * Whether to say that broadcasting ended for want of a permission: only when the system was
 * bringing back a session, so the user is not on screen to see it and had not stopped it.
 */
fun shouldAlertLostPermission(restartedBySystem: Boolean, state: StoredState?): Boolean =
    restartedBySystem && state != null && shouldRestore(state)
