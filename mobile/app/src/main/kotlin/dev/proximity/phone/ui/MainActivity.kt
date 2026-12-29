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
import androidx.compose.material3.TextButton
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
import dev.proximity.phone.R
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.state.StateStore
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
    val store = remember { StateStore.get(context) }
    if (store == null) {
        Text(stringResource(R.string.state_unreadable), Modifier.safeDrawingPadding().padding(20.dp))
        return
    }
    var scanning by rememberSaveable { mutableStateOf(store.state.value.deviceId == null) }
    var toReplace by rememberSaveable { mutableStateOf<String?>(null) }
    var explaining by rememberSaveable { mutableStateOf(false) }
    var saveFailed by rememberSaveable { mutableStateOf(false) }
    var refused by rememberSaveable { mutableStateOf(false) }
    var askBattery by rememberSaveable { mutableStateOf(false) }
    val start = rememberStarter { refused = it }

    fun register(deviceId: String) {
        if (!store.update { it.registered(deviceId, utcNow()) }) {
            saveFailed = true
            return
        }
        // Broadcast the new ID at once if possible, whatever happens to the dialog.
        if (context.hasBluetoothPermissions()) BroadcastService.start(context)
        if (context.missingPermissions().isNotEmpty()) explaining = true
        // Samsung has a second list that Android cannot report on, so explain it regardless.
        askBattery = isSamsung || !context.isExemptFromBatteryOptimisation()
    }

    if (scanning) {
        BackHandler { scanning = false }
        ScanScreen(
            onScanned = {
                scanning = false
                // Only a different ID replaces anything.
                if (store.state.value.deviceId.let { held -> held == null || held == it }) {
                    register(it)
                } else {
                    toReplace = it
                }
            },
            onCancel = { scanning = false },
        )
    } else {
        StatusRoute(
            store = store,
            refused = refused,
            onStart = start,
            onScan = { scanning = true },
        )
    }

    toReplace?.let { deviceId ->
        AlertDialog(
            onDismissRequest = { toReplace = null },
            title = { Text(stringResource(R.string.replace_title)) },
            text = { Text(stringResource(R.string.replace_message)) },
            confirmButton = {
                TextButton(onClick = {
                    toReplace = null
                    register(deviceId)
                }) { Text(stringResource(R.string.replace_confirm)) }
            },
            dismissButton = {
                TextButton(onClick = { toReplace = null }) { Text(stringResource(R.string.cancel)) }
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
                TextButton(onClick = {
                    explaining = false
                    start()
                }) { Text(stringResource(R.string.continue_button)) }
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
                TextButton(onClick = { saveFailed = false }) { Text(stringResource(R.string.ok)) }
            },
        )
    }
}
