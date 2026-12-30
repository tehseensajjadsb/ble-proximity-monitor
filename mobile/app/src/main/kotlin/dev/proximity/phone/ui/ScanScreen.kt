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
import androidx.compose.material3.MaterialTheme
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
fun ScanScreen(onScanned: (QrPayload.Registration) -> Unit, onCancel: () -> Unit) {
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

        if (granted && !cameraFailed) {
            QrCamera(
                onText = { text ->
                    val code = QrPayload.parse(text)
                    if (code == null) {
                        invalidSightings++
                    } else if (!done) {
                        done = true
                        onScanned(code)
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
                    MainButton(stringResource(R.string.allow_camera), { request.launch(Manifest.permission.CAMERA) })
                    if (denied) {
                        Text(stringResource(R.string.camera_denied))
                        SecondButton(stringResource(R.string.open_settings), { context.openAppSettings() })
                    }
                }
            }
        }
        if (showInvalid) {
            Text(stringResource(R.string.scan_invalid, counterpart), color = MaterialTheme.colorScheme.error)
        }
        SecondButton(stringResource(R.string.cancel), onCancel)
    }
}
