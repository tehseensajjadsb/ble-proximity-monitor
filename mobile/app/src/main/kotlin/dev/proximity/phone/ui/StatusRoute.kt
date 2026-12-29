package dev.proximity.phone.ui

import android.Manifest
import android.bluetooth.BluetoothManager
import android.content.Context
import android.os.Build
import android.os.PowerManager
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.service.FeasibilityIdentity
import dev.proximity.phone.service.bluetoothPermissions
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.service.isGranted
import dev.proximity.phone.state.StateStore
import kotlinx.coroutines.delay

/** Gathers what the status screen shows, and carries out its commands. */
@Composable
fun StatusRoute(store: StateStore, onScan: () -> Unit) {
    val context = LocalContext.current
    val state by store.state.collectAsStateWithLifecycle()
    val broadcast by BroadcastState.current.collectAsStateWithLifecycle()
    var denied by rememberSaveable { mutableStateOf(false) }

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

    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        // Notifications are optional; Bluetooth is not.
        denied = !context.hasBluetoothPermissions()
        if (!denied) BroadcastService.start(context)
    }

    StatusScreen(
        ui = StatusUi(
            status = state.status,
            broadcast = broadcast,
            statusAt = state.statusAt,
            // The test build broadcasts these, not the stored ones, until milestone 3.
            deviceId = FeasibilityIdentity.DEVICE_ID,
            instanceId = FeasibilityIdentity.INSTANCE_ID,
            conditions = conditions,
            permissionDenied = denied && conditions.bluetoothPermissionMissing,
        ),
        onStart = {
            val missing = wantedPermissions.filterNot { context.isGranted(it) }
            if (missing.isEmpty()) BroadcastService.start(context) else request.launch(missing.toTypedArray())
        },
        onStop = { BroadcastService.stop(context) },
        onScan = onScan,
        onOpenSettings = { context.openAppSettings() },
    )
}

private val wantedPermissions: List<String> = bluetoothPermissions +
    if (Build.VERSION.SDK_INT >= 33) listOf(Manifest.permission.POST_NOTIFICATIONS) else emptyList()

private fun Context.conditions(): Conditions {
    val adapter = getSystemService(BluetoothManager::class.java).adapter
    return Conditions(
        bluetoothOff = adapter != null && runCatching { !adapter.isEnabled }.getOrDefault(false),
        bluetoothPermissionMissing = !hasBluetoothPermissions(),
        notificationPermissionMissing = Build.VERSION.SDK_INT >= 33 &&
            !isGranted(Manifest.permission.POST_NOTIFICATIONS),
        batteryOptimised = !getSystemService(PowerManager::class.java)
            .isIgnoringBatteryOptimizations(packageName),
    )
}
