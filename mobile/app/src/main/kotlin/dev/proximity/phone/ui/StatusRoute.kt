package dev.proximity.phone.ui

import android.Manifest
import android.bluetooth.BluetoothManager
import android.content.Context
import android.os.Build
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.service.bluetoothPermissions
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.service.isGranted
import dev.proximity.phone.state.StateStore
import java.time.Instant
import kotlinx.coroutines.delay

/** Gathers what the status screen shows, and carries out its commands. */
@Composable
fun StatusRoute(
    store: StateStore,
    refused: Boolean,
    onStart: () -> Unit,
    onScan: () -> Unit,
) {
    val context = LocalContext.current
    val state by store.state.collectAsStateWithLifecycle()
    val broadcast by BroadcastState.current.collectAsStateWithLifecycle()

    // Android announces few of these changes, so look again each second while on screen.
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val conditions by produceState(context.conditions(), lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = context.conditions()
                delay(1000)
            }
        }
    }
    val now by produceState(Instant.now(), lifecycle) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = Instant.now()
                delay(1000)
            }
        }
    }

    val activity = LocalActivity.current
    // Asks again, and goes to the settings once Android will no longer show its own prompt.
    var openIfRefused by remember { mutableStateOf<(Context.() -> Unit)?>(null) }
    var couldAsk by remember { mutableStateOf(true) }
    fun canExplain(permission: String) = activity?.shouldShowRequestPermissionRationale(permission) == true
    val allow = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { results ->
        // A refusal just given is respected. Only a prompt that never appeared leads on.
        val silent = !couldAsk && results.any { (permission, granted) -> !granted && !canExplain(permission) }
        if (silent) openIfRefused?.invoke(context)
    }
    fun allow(permissions: List<String>, settings: Context.() -> Unit) {
        openIfRefused = settings
        couldAsk = permissions.any { canExplain(it) } || !context.hasAsked(permissions)
        context.markAsked(permissions)
        allow.launch(permissions.toTypedArray())
    }

    StatusScreen(
        ui = StatusUi(
            status = state.status,
            broadcast = broadcast,
            statusAt = state.statusAt,
            deviceId = state.deviceId,
            instanceId = state.instanceId,
            conditions = conditions,
            permissionDenied = refused && conditions.bluetoothPermissionMissing,
            confirmationOverdue = state.isConfirmationOverdue(now),
            samsung = isSamsung,
        ),
        actions = StatusActions(
            start = onStart,
            stop = { BroadcastService.stop(context) },
            scan = onScan,
            openSettings = { context.openAppSettings() },
            turnOnBluetooth = { context.openBluetoothSettings() },
            allowBluetooth = { allow(bluetoothPermissions) { openAppSettings() } },
            allowNotifications = {
                if (Build.VERSION.SDK_INT >= 33) {
                    allow(listOf(Manifest.permission.POST_NOTIFICATIONS)) { openNotificationSettings() }
                }
            },
            allowBackground = { context.requestBatteryExemption() },
            openNeverSleeping = { context.openNeverSleepingApps() },
        ),
    )
}

// Android does not say whether it has been asked before, and that decides what a refusal means.
private fun Context.asked() = getSharedPreferences("asked", Context.MODE_PRIVATE)

internal fun Context.hasAsked(permissions: List<String>) = permissions.all { asked().getBoolean(it, false) }

internal fun Context.markAsked(permissions: List<String>) =
    asked().edit().apply { permissions.forEach { putBoolean(it, true) } }.apply()

private fun Context.conditions(): Conditions {
    val adapter = getSystemService(BluetoothManager::class.java).adapter
    return Conditions(
        bluetoothOff = adapter != null && runCatching { !adapter.isEnabled }.getOrDefault(false),
        bluetoothPermissionMissing = !hasBluetoothPermissions(),
        notificationPermissionMissing = Build.VERSION.SDK_INT >= 33 &&
            !isGranted(Manifest.permission.POST_NOTIFICATIONS),
        batteryOptimised = !isExemptFromBatteryOptimisation(),
    )
}
