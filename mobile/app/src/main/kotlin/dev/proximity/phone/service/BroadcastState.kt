package dev.proximity.phone.service

import kotlinx.coroutines.flow.MutableStateFlow

/** What the radio is doing now. Not stored: it is only true while the process lives. */
enum class BroadcastState {
    STOPPED,
    STARTING,
    ON,
    RETRYING,
    BLUETOOTH_OFF,
    UNSUPPORTED,
    NO_PERMISSION,

    /** Android would not let the service run, although the user had not stopped it. */
    REFUSED,
    ;

    companion object {
        val current = MutableStateFlow(STOPPED)
    }
}
