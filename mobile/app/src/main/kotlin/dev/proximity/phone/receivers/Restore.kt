package dev.proximity.phone.receivers

import dev.proximity.phone.state.DeviceState

/** Section 8: broadcasting comes back after a reboot or update if there is an ID to send. */
fun shouldRestore(state: DeviceState): Boolean =
    state.broadcastEnabled && (state.deviceId != null || state.pending != null)

/**
 * Whether to say that broadcasting ended for want of a permission: only when the system was
 * bringing back a session, so the user is not on screen to see it.
 */
fun shouldAlertLostPermission(restartedBySystem: Boolean, state: DeviceState?): Boolean =
    restartedBySystem && state != null && shouldRestore(state)
