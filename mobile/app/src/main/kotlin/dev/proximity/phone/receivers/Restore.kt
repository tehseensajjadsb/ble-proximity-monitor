package dev.proximity.phone.receivers

import dev.proximity.phone.state.StoredState

/** Section 8: broadcasting comes back after a reboot or update whenever there is an ID. */
fun shouldRestore(state: StoredState): Boolean = state.deviceId != null

/**
 * Whether to say that broadcasting ended for want of a permission: only when the system was
 * bringing back a session, so the user is not on screen to see it.
 */
fun shouldAlertLostPermission(restartedBySystem: Boolean, state: StoredState?): Boolean =
    restartedBySystem && state != null && shouldRestore(state)
