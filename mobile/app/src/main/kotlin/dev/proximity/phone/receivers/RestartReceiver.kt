package dev.proximity.phone.receivers

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import dev.proximity.phone.R
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.alert
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.state.EventLog
import dev.proximity.phone.state.StateStore

/**
 * Restarts broadcasting after a reboot or an app update. After a reboot Android delivers this
 * only once the phone has been unlocked, which is also when the saved state can be read.
 * Android 15 and later also send the boot broadcast when a force-stopped app is opened again.
 */
class RestartReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val reason = when (intent.action) {
            Intent.ACTION_BOOT_COMPLETED -> "a reboot or force stop"
            Intent.ACTION_MY_PACKAGE_REPLACED -> "an app update"
            else -> return
        }
        val state = StateStore.get(context)?.state?.value
        if (state == null) {
            EventLog.add(context, "after $reason: the saved state cannot be read")
            context.alert(R.string.broadcast_refused)
            return
        }
        if (!shouldRestore(state)) {
            EventLog.add(context, "after $reason: not restarting, stopped or not registered")
            return
        }
        if (!context.hasBluetoothPermissions()) {
            EventLog.add(context, "after $reason: Bluetooth permission missing")
            context.alert(R.string.broadcast_no_permission)
            return
        }
        EventLog.add(context, "after $reason: restarting")
        try {
            BroadcastService.restore(context)
        } catch (e: RuntimeException) {
            EventLog.add(context, "after $reason: Android refused the start, ${e.javaClass.simpleName}")
            context.alert(R.string.broadcast_refused)
        }
    }
}
