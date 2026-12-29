package dev.proximity.phone.ui

import android.Manifest
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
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
import dev.proximity.phone.service.isGranted
import kotlinx.coroutines.delay

private const val INVALID_MESSAGE_MILLIS = 3_000L

@Composable
fun ScanScreen(onScanned: (deviceId: String) -> Unit, onCancel: () -> Unit) {
    val context = LocalContext.current
    var granted by remember { mutableStateOf(context.isGranted(Manifest.permission.CAMERA)) }
    var denied by rememberSaveable { mutableStateOf(false) }
    var cameraFailed by remember { mutableStateOf(false) }
    // Counts bad codes, so that each new sighting keeps the message up a little longer.
    var invalidSightings by remember { mutableIntStateOf(0) }
    var showInvalid by remember { mutableStateOf(false) }
    var done by remember { mutableStateOf(false) }

    val request = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) {
        granted = it
        denied = !it
    }
    // The permission may have been allowed in the settings.
    LifecycleResumeEffect(Unit) {
        granted = context.isGranted(Manifest.permission.CAMERA)
        onPauseOrDispose {}
    }
    LaunchedEffect(invalidSightings) {
        if (invalidSightings > 0) {
            showInvalid = true
            delay(INVALID_MESSAGE_MILLIS)
            showInvalid = false
        }
    }

    val counterpart = stringResource(R.string.counterpart_name)
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Text(stringResource(R.string.scan_instruction, counterpart), style = MaterialTheme.typography.titleMedium)
        Text(stringResource(R.string.disclosure))

        if (granted && !cameraFailed) {
            QrCamera(
                onText = { text ->
                    val id = QrPayload.parseDeviceId(text)
                    if (id == null) {
                        invalidSightings++
                    } else if (!done) {
                        done = true
                        onScanned(id)
                    }
                },
                onFailed = { cameraFailed = true },
                modifier = Modifier.fillMaxWidth().weight(1f),
            )
        } else {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (cameraFailed) {
                    Text(stringResource(R.string.camera_failed))
                } else {
                    Text(stringResource(R.string.explain_camera, counterpart))
                    Button(onClick = { request.launch(Manifest.permission.CAMERA) }) {
                        Text(stringResource(R.string.allow_camera))
                    }
                    if (denied) {
                        Text(stringResource(R.string.camera_denied))
                        OutlinedButton(onClick = { context.openAppSettings() }) {
                            Text(stringResource(R.string.open_settings))
                        }
                    }
                }
            }
        }
        if (showInvalid) {
            Text(stringResource(R.string.scan_invalid, counterpart), color = MaterialTheme.colorScheme.error)
        }
        OutlinedButton(onClick = onCancel) { Text(stringResource(R.string.cancel)) }
    }
}
