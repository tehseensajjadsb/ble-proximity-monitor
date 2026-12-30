package dev.proximity.phone.ui

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import dev.proximity.phone.R
import dev.proximity.phone.protocol.QrPayload
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.state.DeviceStore
import dev.proximity.phone.state.utcNow

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            AppTheme { Surface(Modifier.fillMaxSize()) { App() } }
        }
    }
}

@Composable
fun AppTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme(),
        content = content,
    )
}

/** Two screens: the scanner, shown first on an unregistered phone, and the status. */
@Composable
private fun App() {
    val context = LocalContext.current
    val store = remember { DeviceStore.get(context) }
    if (store == null) {
        Text(stringResource(R.string.state_unreadable), Modifier.safeDrawingPadding().padding(20.dp))
        return
    }
    var scanning by rememberSaveable {
        mutableStateOf(store.state.value.run { deviceId == null && pending == null })
    }
    // Holds the code's secret, so it is not saved with the activity.
    var toReplace by remember { mutableStateOf<QrPayload.Registration?>(null) }
    var explaining by rememberSaveable { mutableStateOf(false) }
    var saveFailed by rememberSaveable { mutableStateOf(false) }
    var refused by rememberSaveable { mutableStateOf(false) }
    var showInfo by rememberSaveable { mutableStateOf(false) }
    var askBattery by rememberSaveable { mutableStateOf(false) }
    val start = rememberStarter { refused = it }

    // Broadcasting needs no button: a phone with an ID starts whenever the app is on screen,
    // which also covers coming back from allowing the permission. The service waits for Bluetooth.
    LifecycleResumeEffect(Unit) {
        val state = store.state.value
        val something = state.deviceId != null || state.pending != null || store.attempt.value != null
        if (something && context.hasBluetoothPermissions()) {
            BroadcastService.start(context)
        }
        onPauseOrDispose {}
    }

    fun register(code: QrPayload.Registration) {
        if (!store.scanned(code.deviceId, code.secret, utcNow())) {
            saveFailed = true
            return
        }
        // Start registering at once if possible, whatever happens to the dialog.
        if (context.hasBluetoothPermissions()) BroadcastService.start(context)
        if (context.missingPermissions().isNotEmpty()) explaining = true
        askBattery = !context.isExemptFromBatteryOptimisation()
    }

    if (scanning) {
        BackHandler { scanning = false }
        ScanScreen(
            onScanned = {
                scanning = false
                // Only a different ID replaces anything.
                val state = store.state.value
                if (state.deviceId == null || it.deviceId in listOf(state.deviceId, state.pending?.deviceId)) {
                    register(it)
                } else {
                    toReplace = it
                }
            },
            onCancel = { scanning = false },
        )
    } else if (showInfo) {
        InfoScreen(store, onBack = { showInfo = false })
    } else {
        StatusRoute(
            store = store,
            refused = refused,
            onScan = { scanning = true },
            onInfo = { showInfo = true },
        )
    }

    toReplace?.let { code ->
        AlertDialog(
            onDismissRequest = { toReplace = null },
            title = { Text(stringResource(R.string.replace_title)) },
            text = { Text(stringResource(R.string.replace_message)) },
            confirmButton = {
                DialogButton(stringResource(R.string.replace_confirm), {
                    toReplace = null
                    register(code)
                })
            },
            dismissButton = {
                DialogDismissButton(stringResource(R.string.cancel), { toReplace = null })
            },
        )
    }
    if (explaining) {
        AlertDialog(
            onDismissRequest = { explaining = false },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Text(stringResource(R.string.explain_bluetooth, stringResource(R.string.counterpart_name)))
                    Text(stringResource(R.string.explain_notifications))
                }
            },
            confirmButton = {
                DialogButton(stringResource(R.string.continue_button), {
                    explaining = false
                    start()
                })
            },
        )
    }
    // One question at a time: permissions first.
    if (askBattery && !explaining && !scanning && toReplace == null) {
        BatteryDialog(onDone = { askBattery = false })
    }
    if (saveFailed) {
        AlertDialog(
            onDismissRequest = { saveFailed = false },
            text = { Text(stringResource(R.string.register_not_saved)) },
            confirmButton = {
                DialogButton(stringResource(R.string.ok), { saveFailed = false })
            },
        )
    }
}
