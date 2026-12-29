package dev.proximity.phone.receivers

import dev.proximity.phone.state.StoredState

/**
 * Section 8: broadcasting comes back after a reboot or update only if there is an ID and the
 * user has not stopped it.
 */
fun shouldRestore(state: StoredState): Boolean = state.broadcastEnabled && state.deviceId != null
