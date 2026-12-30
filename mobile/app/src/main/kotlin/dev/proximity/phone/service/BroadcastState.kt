package dev.proximity.phone.service

import java.util.UUID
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

    /** There is an ID but not its keys, so nothing can be sent for it. */
    NO_KEYS,
    ;

    companion object {
        val current = MutableStateFlow(STOPPED)

        /** The frame last given to the radio, or null if none is wanted on air. */
        val frame = MutableStateFlow<UUID?>(null)
    }
}
