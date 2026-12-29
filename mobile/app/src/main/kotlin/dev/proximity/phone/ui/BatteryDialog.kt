package dev.proximity.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import dev.proximity.phone.R

/** Asked once after registration (section 9). */
@Composable
fun BatteryDialog(onDone: () -> Unit) {
    val context = LocalContext.current
    var exempt by remember { mutableStateOf(context.isExemptFromBatteryOptimisation()) }
    // Look again on coming back from the system's prompt or settings.
    LifecycleResumeEffect(Unit) {
        exempt = context.isExemptFromBatteryOptimisation()
        onPauseOrDispose {}
    }
    val appName = stringResource(R.string.app_name)

    AlertDialog(
        onDismissRequest = onDone,
        title = { Text(stringResource(R.string.battery_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                if (exempt) {
                    Text(stringResource(R.string.battery_done, appName))
                } else {
                    Text(stringResource(R.string.battery_explain, appName))
                    Button(onClick = { context.requestBatteryExemption() }) {
                        Text(stringResource(R.string.battery_allow))
                    }
                }
                if (isSamsung) {
                    Text(stringResource(R.string.samsung_explain, appName))
                    Button(onClick = { context.openNeverSleepingApps() }) {
                        Text(stringResource(R.string.samsung_open))
                    }
                }
            }
        },
        confirmButton = { TextButton(onClick = onDone) { Text(stringResource(R.string.done)) } },
    )
}
