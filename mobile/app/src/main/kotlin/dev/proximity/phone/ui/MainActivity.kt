package dev.proximity.phone.ui

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import dev.proximity.phone.R
import dev.proximity.phone.protocol.IdentityFrame
import dev.proximity.phone.service.BroadcastService
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.service.FeasibilityIdentity
import dev.proximity.phone.service.bluetoothPermissions
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.service.isGranted
import dev.proximity.phone.state.EventLog
import dev.proximity.phone.state.StateStore
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

private val startable =
    setOf(BroadcastState.STOPPED, BroadcastState.NO_PERMISSION, BroadcastState.REFUSED)

/** Milestone 0 screen. The real scan and status screens come in milestone 2. */
class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) {
                Surface(Modifier.fillMaxSize()) { TestScreen() }
            }
        }
    }
}

@Composable
private fun TestScreen() {
    val context = LocalContext.current
    val opened = remember { StateStore.get(context) }
    if (opened == null) {
        Text(stringResource(R.string.state_unreadable), Modifier.safeDrawingPadding().padding(20.dp))
        return
    }
    TestScreen(opened)
}

@Composable
private fun TestScreen(store: StateStore) {
    val context = LocalContext.current
    val state by store.state.collectAsStateWithLifecycle()
    val broadcast by BroadcastState.current.collectAsStateWithLifecycle()
    var denied by rememberSaveable { mutableStateOf(false) }
    val log by produceState("") {
        while (true) {
            value = withContext(Dispatchers.IO) { EventLog.tail(context, 8_000) }
            delay(1000)
        }
    }

    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) {
        // Notifications are optional; Bluetooth is not.
        denied = !context.hasBluetoothPermissions()
        if (!denied) BroadcastService.start(context)
    }
    val wanted = bluetoothPermissions +
        if (Build.VERSION.SDK_INT >= 33) listOf(Manifest.permission.POST_NOTIFICATIONS) else emptyList()
    val missing = wanted.filterNot { context.isGranted(it) }

    Column(
        Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .verticalScroll(rememberScrollState())
            .padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(stringResource(R.string.app_name), style = MaterialTheme.typography.headlineMedium)
        Text(stringResource(R.string.disclosure))
        Text(stringResource(R.string.test_build), style = MaterialTheme.typography.bodySmall)

        Text(stringResource(statusTitle(state.status)), style = MaterialTheme.typography.titleLarge)
        Text(stringResource(statusMessage(state.status)))
        state.statusAt?.let { Text(stringResource(R.string.status_received, localTime(it))) }
        Text(stringResource(broadcastText(broadcast)), style = MaterialTheme.typography.titleMedium)

        if (broadcast in startable) {
            if (Manifest.permission.BLUETOOTH_ADVERTISE in missing ||
                Manifest.permission.BLUETOOTH_CONNECT in missing
            ) {
                Text(stringResource(R.string.explain_bluetooth, stringResource(R.string.counterpart_name)))
            }
            if (Manifest.permission.POST_NOTIFICATIONS in missing) {
                Text(stringResource(R.string.explain_notifications))
            }
            Button(onClick = {
                if (missing.isEmpty()) BroadcastService.start(context) else request.launch(missing.toTypedArray())
            }) { Text(stringResource(R.string.start)) }
        } else {
            Button(onClick = { BroadcastService.stop(context) }) { Text(stringResource(R.string.stop)) }
        }
        if (denied) {
            Text(stringResource(R.string.permission_denied))
            OutlinedButton(onClick = {
                context.startActivity(
                    Intent(
                        Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                        Uri.fromParts("package", context.packageName, null),
                    ),
                )
            }) { Text(stringResource(R.string.open_settings)) }
        }

        Text(
            stringResource(
                R.string.identifiers,
                FeasibilityIdentity.DEVICE_ID,
                FeasibilityIdentity.INSTANCE_ID,
                IdentityFrame.encode(FeasibilityIdentity.DEVICE_ID, FeasibilityIdentity.INSTANCE_ID).toString(),
            ),
            style = MaterialTheme.typography.bodySmall,
        )

        OutlinedButton(onClick = {
            val send = Intent(Intent.ACTION_SEND)
                .setType("text/plain")
                // Android limits how much an intent can carry, so only the newest part goes.
                .putExtra(Intent.EXTRA_TEXT, EventLog.tail(context, 100_000))
            context.startActivity(Intent.createChooser(send, null))
        }) { Text(stringResource(R.string.share_log)) }
        Text(
            log.trimEnd().lines().takeLast(40).asReversed().joinToString("\n"),
            fontFamily = FontFamily.Monospace,
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

private fun localTime(utc: String): String = DateTimeFormatter
    .ofLocalizedDateTime(FormatStyle.MEDIUM)
    .withZone(ZoneId.systemDefault())
    .format(Instant.parse(utc))
