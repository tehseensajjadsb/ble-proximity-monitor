package dev.proximity.phone.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.PreviewParameter
import androidx.compose.ui.tooling.preview.PreviewParameterProvider
import androidx.compose.ui.unit.dp
import dev.proximity.phone.R
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.state.DeviceStatus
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
    val status: DeviceStatus,
    val broadcast: BroadcastState,
    val statusAt: String?,
    /** Null unless a registration is waiting. */
    val waiting: Waiting? = null,
    val conditions: Conditions = Conditions(),
    val permissionDenied: Boolean = false,
    val confirmationOverdue: Boolean = false,
    val samsung: Boolean = false,
)

data class StatusActions(
    val scan: () -> Unit = {},
    val cancel: () -> Unit = {},
    val info: () -> Unit = {},
    val openSettings: () -> Unit = {},
    val turnOnBluetooth: () -> Unit = {},
    val allowBluetooth: () -> Unit = {},
    val allowNotifications: () -> Unit = {},
    val allowBackground: () -> Unit = {},
    val openNeverSleeping: () -> Unit = {},
)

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

        StatusCard(ui.status, ui.broadcast == BroadcastState.ON, ui.statusAt, ui.confirmationOverdue, ui.waiting)
        if (ui.waiting != null) SecondButton(stringResource(R.string.cancel), actions.cancel)
        Warnings(ui.conditions, actions)

        SendingCard(ui.broadcast)
        if (ui.permissionDenied) {
            Text(stringResource(R.string.permission_denied))
            SecondButton(stringResource(R.string.open_settings), actions.openSettings)
        }

        SecondButton(stringResource(R.string.scan_new_code), actions.scan)
        if (offersNeverSleeping(ui.samsung, ui.conditions.batteryOptimised)) {
            Text(
                stringResource(R.string.samsung_explain, stringResource(R.string.app_name)),
                style = MaterialTheme.typography.bodySmall,
            )
            SecondButton(stringResource(R.string.samsung_open), actions.openNeverSleeping)
        }
        SecondButton(stringResource(R.string.info), actions.info)
    }
}

/** Problems that need action stand out by icon and text, not only by colour. */
@Composable
private fun StatusCard(
    status: DeviceStatus,
    broadcasting: Boolean,
    statusAt: String?,
    confirmationOverdue: Boolean,
    waiting: Waiting?,
) {
    val needsAttention = status == DeviceStatus.REPLACED
    val icon = R.drawable.ic_warning.takeIf { needsAttention }
    ToneCard(statusTone(status), icon, stringResource(statusTitle(status))) {
        Text(stringResource(statusMessage(status, broadcasting), stringResource(R.string.counterpart_name)))
        waiting?.number?.let {
            Text(stringResource(R.string.check_number), style = MaterialTheme.typography.titleMedium)
            Text(it, style = MaterialTheme.typography.displayLarge, fontFamily = FontFamily.Monospace)
            Text(stringResource(R.string.check_number_compare))
        }
        if (waiting?.numberLost == true) Text(stringResource(R.string.check_number_lost))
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

/** Whether the phone is sending its ID now. It cannot know whether anything hears it. */
@Composable
private fun SendingCard(broadcast: BroadcastState) {
    val sending = broadcast == BroadcastState.ON
    ToneCard(
        broadcastTone(broadcast),
        if (sending) R.drawable.ic_broadcast else R.drawable.ic_warning,
        stringResource(if (sending) R.string.sending_title else R.string.not_sending_title),
    ) {
        Text(stringResource(broadcastText(broadcast)))
    }
}

@Composable
private fun ToneCard(tone: Tone, icon: Int?, title: String, content: @Composable ColumnScope.() -> Unit) {
    val (background, text) = tone.colours()
    Card(
        Modifier.fillMaxWidth(),
        colors = CardDefaults.cardColors(containerColor = background, contentColor = text),
    ) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                icon?.let { Icon(painterResource(it), null, Modifier.padding(end = 12.dp)) }
                Text(title, style = MaterialTheme.typography.titleLarge)
            }
            content()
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
            MainButton(stringResource(action), onClick)
        }
    }
}

private fun localTime(utc: String): String = DateTimeFormatter
    .ofLocalizedDateTime(FormatStyle.MEDIUM)
    .withZone(ZoneId.systemDefault())
    .format(Instant.parse(utc))

private class Statuses : PreviewParameterProvider<DeviceStatus> {
    override val values = DeviceStatus.entries.asSequence()
}

@Preview(showBackground = true)
@Composable
private fun StatusScreenPreview(@PreviewParameter(Statuses::class) status: DeviceStatus) {
    AppTheme {
        Surface {
            StatusScreen(
                StatusUi(
                    status = status,
                    broadcast = if (status == DeviceStatus.UNREGISTERED) BroadcastState.STOPPED else BroadcastState.ON,
                    statusAt = "2026-12-29T17:48:04.000Z".takeUnless {
                        status == DeviceStatus.UNREGISTERED || status == DeviceStatus.WAITING
                    },
                    waiting = Waiting(number = "687052", warnOnCancel = true)
                        .takeIf { status == DeviceStatus.WAITING },
                    conditions = Conditions(batteryOptimised = status == DeviceStatus.WAITING),
                ),
                StatusActions(),
            )
        }
    }
}
