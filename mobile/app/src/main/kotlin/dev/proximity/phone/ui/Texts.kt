package dev.proximity.phone.ui

import dev.proximity.phone.R
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.state.Status

fun statusTitle(status: Status): Int = when (status) {
    Status.UNREGISTERED -> R.string.status_unregistered_title
    Status.WAITING -> R.string.status_waiting_title
    Status.ACTIVE -> R.string.status_active_title
    Status.CONFLICT -> R.string.status_conflict_title
    Status.REPLACED -> R.string.status_replaced_title
}

/** [broadcasting] is what the radio is doing now, so that the message never claims more. */
fun statusMessage(status: Status, broadcasting: Boolean): Int = when (status) {
    Status.UNREGISTERED -> R.string.status_unregistered_message
    Status.WAITING -> R.string.status_waiting_message
    Status.ACTIVE ->
        if (broadcasting) R.string.status_active_message else R.string.status_active_silent_message
    Status.CONFLICT -> R.string.status_conflict_message
    Status.REPLACED -> R.string.status_replaced_message
}

fun broadcastText(state: BroadcastState): Int = when (state) {
    BroadcastState.STOPPED -> R.string.broadcast_stopped
    BroadcastState.STARTING -> R.string.broadcast_starting
    BroadcastState.ON -> R.string.broadcast_on
    BroadcastState.RETRYING -> R.string.broadcast_retrying
    BroadcastState.BLUETOOTH_OFF -> R.string.broadcast_bluetooth_off
    BroadcastState.UNSUPPORTED -> R.string.broadcast_unsupported
    BroadcastState.NO_PERMISSION -> R.string.broadcast_no_permission
    BroadcastState.REFUSED -> R.string.broadcast_refused
}
