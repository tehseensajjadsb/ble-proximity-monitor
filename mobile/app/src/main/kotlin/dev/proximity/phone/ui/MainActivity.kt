package dev.proximity.phone.ui

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.BackHandler
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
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
import dev.proximity.phone.state.StateStore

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
    var scannedId by rememberSaveable { mutableStateOf<String?>(null) }

    if (scanning) {
        BackHandler { scanning = false }
        ScanScreen(
            onScanned = {
                scannedId = it
                scanning = false
            },
            onCancel = { scanning = false },
        )
    } else {
        StatusRoute(store, onScan = { scanning = true })
    }

    // Milestone 2 stops here: saving a scanned ID is milestone 3.
    scannedId?.let { id ->
        AlertDialog(
            onDismissRequest = { scannedId = null },
            text = { Text(stringResource(R.string.scan_not_saved, id)) },
            confirmButton = {
                TextButton(onClick = { scannedId = null }) { Text(stringResource(R.string.ok)) }
            },
        )
    }
}
