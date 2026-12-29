package dev.proximity.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.compose.ui.tooling.preview.PreviewParameterProvider
import androidx.compose.ui.unit.dp
import dev.proximity.phone.R
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.state.Status
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

data class Conditions(
    val bluetoothOff: Boolean = false,
    val bluetoothPermissionMissing: Boolean = false,
    val notificationPermissionMissing: Boolean = false,
    val batteryOptimised: Boolean = false,
)

data class StatusUi(
    val status: Status,
    val broadcast: BroadcastState,
    val statusAt: String?,
    val deviceId: String?,
    val instanceId: String,
    val conditions: Conditions = Conditions(),
    val permissionDenied: Boolean = false,
    val confirmationOverdue: Boolean = false,
    val samsung: Boolean = false,
)

data class StatusActions(
    val start: () -> Unit = {},
    val stop: () -> Unit = {},
    val scan: () -> Unit = {},
    val openSettings: () -> Unit = {},
    val turnOnBluetooth: () -> Unit = {},
    val allowBluetooth: () -> Unit = {},
    val allowNotifications: () -> Unit = {},
    val allowBackground: () -> Unit = {},
    val openNeverSleeping: () -> Unit = {},
)

private val startable =
    setOf(BroadcastState.STOPPED, BroadcastState.NO_PERMISSION, BroadcastState.REFUSED)

@Composable
fun StatusScreen(ui: StatusUi, actions: StatusActions) {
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

        StatusCard(ui.status, ui.statusAt, ui.confirmationOverdue)
        Warnings(ui.conditions, actions)

        Text(stringResource(broadcastText(ui.broadcast)), style = MaterialTheme.typography.titleMedium)
        if (ui.broadcast in startable) {
            // Before registration there is nothing to broadcast.
            Button(onClick = actions.start, enabled = ui.deviceId != null) { Text(stringResource(R.string.start)) }
        } else {
            Button(onClick = actions.stop) { Text(stringResource(R.string.stop)) }
        }
        if (ui.permissionDenied) {
            Text(stringResource(R.string.permission_denied))
            OutlinedButton(onClick = actions.openSettings) { Text(stringResource(R.string.open_settings)) }
        }

        OutlinedButton(onClick = actions.scan) { Text(stringResource(R.string.scan_new_code)) }
        // Android cannot say whether the app is on Samsung's list, so the way there stays.
        if (ui.samsung) {
            Text(
                stringResource(R.string.samsung_explain, stringResource(R.string.app_name)),
                style = MaterialTheme.typography.bodySmall,
            )
            OutlinedButton(onClick = actions.openNeverSleeping) { Text(stringResource(R.string.samsung_open)) }
        }
        Text(
            stringResource(R.string.identifiers, ui.deviceId ?: "\u2013", ui.instanceId),
            style = MaterialTheme.typography.bodySmall,
        )
    }
}

/** Problems that need action stand out by icon and text, not only by colour. */
@Composable
private fun StatusCard(status: Status, statusAt: String?, confirmationOverdue: Boolean) {
    val needsAttention = status == Status.CONFLICT || status == Status.REPLACED
    val colours = MaterialTheme.colorScheme
    Card(
        Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(
            containerColor = if (needsAttention) colours.errorContainer else colours.surfaceVariant,
            contentColor = if (needsAttention) colours.onErrorContainer else colours.onSurfaceVariant,
        ),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                if (needsAttention) {
                    Icon(painterResource(R.drawable.ic_warning), null, Modifier.padding(end = 12.dp))
                }
                Text(stringResource(statusTitle(status)), style = MaterialTheme.typography.titleLarge)
            }
            Text(stringResource(statusMessage(status)))
            if (confirmationOverdue) Text(stringResource(R.string.confirmation_overdue))
            // The time is shown so that an old status is not read as a live one.
            statusAt?.let {
                Text(
                    stringResource(R.string.status_received, localTime(it)),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

@Composable
private fun Warnings(conditions: Conditions, actions: StatusActions) {
    if (conditions.bluetoothOff) {
        Warning(stringResource(R.string.warning_bluetooth_off), R.string.turn_on, actions.turnOnBluetooth)
    }
    if (conditions.bluetoothPermissionMissing) {
        Warning(
            stringResource(R.string.explain_bluetooth, stringResource(R.string.counterpart_name)),
            R.string.allow_nearby,
            actions.allowBluetooth,
        )
    }
    if (conditions.notificationPermissionMissing) {
        Warning(
            stringResource(R.string.warning_notification_permission),
            R.string.allow_notifications,
            actions.allowNotifications,
        )
    }
    if (conditions.batteryOptimised) {
        Warning(stringResource(R.string.warning_battery), R.string.battery_allow, actions.allowBackground)
    }
}

/** What is wrong, and a button that goes where it can be put right. */
@Composable
private fun Warning(text: String, action: Int, onClick: () -> Unit) {
    Row(verticalAlignment = Alignment.Top) {
        Icon(
            painterResource(R.drawable.ic_warning),
            null,
            Modifier.padding(end = 12.dp),
            tint = MaterialTheme.colorScheme.error,
        )
        Column {
            Text(text)
            TextButton(onClick = onClick, contentPadding = PaddingValues(0.dp)) {
                Text(stringResource(action))
            }
        }
    }
}

private fun localTime(utc: String): String = DateTimeFormatter
    .ofLocalizedDateTime(FormatStyle.MEDIUM)
    .withZone(ZoneId.systemDefault())
    .format(Instant.parse(utc))

private class Statuses : PreviewParameterProvider<Status> {
    override val values = Status.entries.asSequence()
}

@Preview(showBackground = true)
@Composable
private fun StatusScreenPreview(@PreviewParameter(Statuses::class) status: Status) {
    AppTheme {
        Surface {
            StatusScreen(
                StatusUi(
                    status = status,
                    broadcast = if (status == Status.UNREGISTERED) BroadcastState.STOPPED else BroadcastState.ON,
                    statusAt = "2026-12-29T17:48:04.000Z".takeUnless {
                        status == Status.UNREGISTERED || status == Status.WAITING
                    },
                    deviceId = "7f3c9a524b1e".takeUnless { status == Status.UNREGISTERED },
                    instanceId = "a1b2c3d4",
                    conditions = Conditions(batteryOptimised = status == Status.WAITING),
                ),
                StatusActions(),
            )
        }
    }
}
