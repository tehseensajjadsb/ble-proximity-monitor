package dev.proximity.phone.ui

import android.Manifest
import android.bluetooth.BluetoothManager
import android.content.Context
import android.os.BatteryManager
import android.os.Build
import android.os.PowerManager
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import dev.proximity.phone.R
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.service.hasBluetoothPermissions
import dev.proximity.phone.service.isGranted
import dev.proximity.phone.state.DeviceState
import dev.proximity.phone.state.DeviceStore
import dev.proximity.phone.state.EventLog
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

private const val LOG_LINES = 200

private data class Info(val facts: List<Pair<String, List<Pair<String, String>>>>, val log: List<String>)

/** Everything the app knows about this phone, and what it has been doing, newest first. */
@Composable
fun InfoScreen(store: DeviceStore, onBack: () -> Unit) {
    val context = LocalContext.current
    val state by store.state.collectAsStateWithLifecycle()
    val broadcast by BroadcastState.current.collectAsStateWithLifecycle()
    val frame by BroadcastState.frame.collectAsStateWithLifecycle()
    val attempt by store.attempt.collectAsStateWithLifecycle()
    val radio = stringResource(broadcastText(broadcast))
    val status = stringResource(statusTitle(state.shownStatus(attempt, Instant.now())))
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    val info by produceState(Info(emptyList(), emptyList()), lifecycle, state, broadcast, attempt, frame) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            while (true) {
                value = withContext(Dispatchers.IO) {
                    Info(context.facts(state, frame?.toString(), status, radio), EventLog.newest(context, LOG_LINES).map { logLine(it) })
                }
                delay(1000)
            }
        }
    }

    BackHandler(onBack = onBack)
    // Details above and the log below, each scrolling by itself.
    Column(
        Modifier.fillMaxSize().safeDrawingPadding().padding(20.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        SecondButton(stringResource(R.string.back), onBack)
        SelectionContainer(Modifier.weight(1f)) {
            LazyColumn(Modifier.fillMaxSize(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                for ((heading, rows) in info.facts) {
                    item { Text(heading, style = MaterialTheme.typography.titleLarge) }
                    items(rows) { (name, value) -> Text("$name: $value") }
                }
            }
        }
        Text(stringResource(R.string.info_log), style = MaterialTheme.typography.titleLarge)
        LiveLog(info.log, Modifier.fillMaxWidth().weight(1f))
    }
}

/**
 * The log as text, newest at the bottom. It follows new lines until the reader scrolls back,
 * and follows again once they return to the bottom. [newestFirst] is drawn from the bottom up.
 */
@Composable
private fun LiveLog(newestFirst: List<String>, modifier: Modifier) {
    val list = rememberLazyListState()
    var follow by remember { mutableStateOf(true) }
    LaunchedEffect(list.isScrollInProgress) {
        if (!list.isScrollInProgress) {
            follow = list.firstVisibleItemIndex == 0 && list.firstVisibleItemScrollOffset == 0
        }
    }
    LaunchedEffect(newestFirst) { if (follow) list.scrollToItem(0) }
    // Keys keep the reader's place as lines arrive. Equal lines are told apart by their order.
    val seen = HashMap<String, Int>()
    val keys = newestFirst.asReversed().map { "${seen.merge(it, 1, Int::plus)} $it" }.asReversed()

    Surface(
        modifier,
        color = MaterialTheme.colorScheme.surfaceVariant,
        shape = MaterialTheme.shapes.medium,
    ) {
        SelectionContainer {
            LazyColumn(
                Modifier.fillMaxSize(),
                state = list,
                reverseLayout = true,
                contentPadding = PaddingValues(12.dp),
            ) {
                items(newestFirst.size, key = { keys[it] }) {
                    Text(newestFirst[it], style = MaterialTheme.typography.bodySmall, fontFamily = FontFamily.Monospace)
                }
            }
        }
    }
}

private fun yesNo(value: Boolean) = if (value) "Yes" else "No"

private fun Context.facts(state: DeviceState, frame: String?, status: String, radio: String): List<Pair<String, List<Pair<String, String>>>> {
    val adapter = getSystemService(BluetoothManager::class.java).adapter
    val power = getSystemService(PowerManager::class.java)
    val battery = getSystemService(BatteryManager::class.java)
    // Some of these throw on older Android without a permission; say so rather than fail.
    fun read(value: () -> String) = runCatching(value).getOrDefault("Not available")
    fun time(utc: String?) = utc?.let { localStamp(it) } ?: "\u2013"
    return listOf(
        "Identity" to listOf(
            "Device ID" to (state.deviceId ?: "\u2013"),
            "New ID awaiting approval" to (state.pending?.deviceId ?: "\u2013"),
            "Signal code" to (frame ?: "\u2013"),
        ),
        "Registration" to listOf(
            "Status" to status,
            "Code scanned" to time(state.pending?.scannedAt ?: state.registeredAt),
            "Status received" to time(state.statusAt),
        ),
        "Bluetooth" to listOf(
            "Signal" to radio,
            "Bluetooth on" to read { yesNo(adapter.isEnabled) },
            "Can send a signal" to read {
                if (adapter.isEnabled) yesNo(adapter.bluetoothLeAdvertiser != null) else "Unknown while Bluetooth is off"
            },
        ),
        "Permissions" to buildList {
            add("Nearby devices" to yesNo(hasBluetoothPermissions()))
            if (Build.VERSION.SDK_INT >= 33) {
                add("Notifications" to yesNo(isGranted(Manifest.permission.POST_NOTIFICATIONS)))
            }
            add("Camera" to yesNo(isGranted(Manifest.permission.CAMERA)))
        },
        "Power" to listOf(
            "Battery" to read { "${battery.getIntProperty(BatteryManager.BATTERY_PROPERTY_CAPACITY)}%" },
            "Charging" to yesNo(battery.isCharging),
            "Exempt from battery optimisation" to yesNo(isExemptFromBatteryOptimisation()),
            "Power saving" to yesNo(power.isPowerSaveMode),
        ),
        "Phone" to listOf(
            "Maker" to Build.MANUFACTURER,
            "Model" to Build.MODEL,
            "Android" to "${Build.VERSION.RELEASE} (API ${Build.VERSION.SDK_INT})",
            "App version" to read { packageManager.getPackageInfo(packageName, 0).versionName ?: "Not available" },
        ),
    )
}

private val stamp = DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss")

internal fun localStamp(utc: String, zone: ZoneId = ZoneId.systemDefault()): String =
    stamp.withZone(zone).format(Instant.parse(utc))

/** A stored line starts with a UTC time, shown in local time. Anything else is shown as it is. */
internal fun logLine(line: String, zone: ZoneId = ZoneId.systemDefault()): String {
    val time = line.substringBefore(' ')
    return runCatching { "${localStamp(time, zone)}  ${line.substringAfter(' ')}" }.getOrDefault(line)
}
