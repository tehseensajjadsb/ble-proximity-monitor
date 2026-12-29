package dev.proximity.phone.ui

import android.Manifest
import android.content.Context
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.ui.platform.LocalContext
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.bluetoothPermissions
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.service.isGranted

private val wantedPermissions: List<String> = bluetoothPermissions +
    if (Build.VERSION.SDK_INT >= 33) listOf(Manifest.permission.POST_NOTIFICATIONS) else emptyList()

fun Context.missingPermissions(): List<String> = wantedPermissions.filterNot { isGranted(it) }

/**
 * Starts broadcasting, asking for any missing permission first. The caller must already have
 * explained them. [onResult] reports whether a required one was refused.
 */
@Composable
fun rememberStarter(onResult: (refused: Boolean) -> Unit): () -> Unit {
    val context = LocalContext.current
    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        // Notifications are optional; Bluetooth is not.
        val refused = !context.hasBluetoothPermissions()
        onResult(refused)
        if (!refused) BroadcastService.start(context)
    }
    return {
        val missing = context.missingPermissions()
        if (missing.isEmpty()) {
            BroadcastService.start(context)
        } else {
            context.markAsked(missing)
            request.launch(missing.toTypedArray())
        }
    }
}
