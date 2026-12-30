package dev.proximity.phone.service

import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationManager
import android.app.Service
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
import android.app.AlarmManager
import android.app.PendingIntent
import android.bluetooth.le.AdvertisingSetCallback
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.BatteryManager
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import android.os.SystemClock
import androidx.core.content.ContextCompat
import dev.proximity.phone.protocol.Frames
import dev.proximity.phone.protocol.GattError
import dev.proximity.phone.protocol.PairingExchange
import dev.proximity.phone.receivers.shouldAlertLostPermission
import dev.proximity.phone.state.Attempt
import dev.proximity.phone.state.DeviceState
import dev.proximity.phone.state.DeviceStatus
import dev.proximity.phone.state.DeviceStore
import dev.proximity.phone.state.EventLog
import dev.proximity.phone.state.utcNow
import dev.proximity.phone.ui.broadcastText
import dev.proximity.phone.ui.statusTitle
import java.time.Instant
import java.util.UUID

/**
 * Foreground service that owns the advertiser and the GATT server (section 8). [refresh] works
 * out what should be on air from the stored state and the clock; everything that can change
 * the answer calls it.
 */
@SuppressLint("MissingPermission") // Checked in onStartCommand before any Bluetooth call.
class BroadcastService : Service(), StatusGattServer.Listener {
    private val handler = Handler(Looper.getMainLooper())
    private val retries = RetrySchedule(SystemClock::elapsedRealtime)
    private val awakeBudget = AwakeBudget(SystemClock::elapsedRealtime)
    private val wakeLock by lazy {
        powerManager.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, WAKE_LOCK_TAG)
            .apply { setReferenceCounted(false) }
    }
    private val advertiser =
        Advertiser(handler, ::onAdvertisingStarted, ::onAdvertisingFailed, ::onAdvertisingDataSet)
    private var gattServer: StatusGattServer? = null
    private var gattReady = false
    private var exchange: PairingExchange? = null
    private var exchangeFor: Attempt? = null

    private val retry = Runnable {
        if (gattReady) refresh(restart = true) else openBluetooth()
    }
    private val changeDue = Runnable { refresh() }
    private val serviceAddedTimeout = Runnable { gattFailed("no onServiceAdded") }

    private val store: DeviceStore?
        get() = DeviceStore.get(this)
    private val adapter: BluetoothAdapter?
        get() = getSystemService(BluetoothManager::class.java).adapter

    private val bluetoothReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR)) {
                BluetoothAdapter.STATE_TURNING_OFF, BluetoothAdapter.STATE_OFF -> {
                    log("Bluetooth off")
                    closeBluetooth()
                    setState(BroadcastState.BLUETOOTH_OFF)
                }
                BluetoothAdapter.STATE_ON -> {
                    log("Bluetooth on")
                    closeBluetooth()
                    openBluetooth()
                }
            }
        }
    }

    // The alarm for the next code change, or for a registration running out of time.
    private val alarmReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            // The alarm's own wake lock ends when this returns, before the radio has answered.
            if (!wakeLock.isHeld) wakeLock.acquire(CHANGE_AWAKE_MILLIS)
            refresh()
        }
    }
    private val alarm by lazy {
        PendingIntent.getBroadcast(
            this,
            0,
            Intent(ACTION_CHANGE).setPackage(packageName),
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    // Logged, as evidence of the phone's condition during a hardware test.
    private val screenReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.action) {
                Intent.ACTION_SCREEN_OFF -> log("screen off")
                Intent.ACTION_SCREEN_ON -> log("screen on")
                Intent.ACTION_USER_PRESENT -> log("unlocked")
                Intent.ACTION_POWER_CONNECTED -> log("power connected")
                Intent.ACTION_POWER_DISCONNECTED -> log("power disconnected")
                PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED -> log("doze=${powerManager.isDeviceIdleMode}")
                Intent.ACTION_TIME_CHANGED -> log("the clock was changed")
            }
            // A timer may be late, or the clock may have moved, so look again.
            if (gattReady) refresh()
        }
    }

    private val powerManager: PowerManager
        get() = getSystemService(PowerManager::class.java)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        log("app version ${packageManager.getPackageInfo(packageName, 0).versionName}")
        createChannel()
        // System broadcasts need no exported flag, and Bluetooth's come from outside the system UID.
        registerReceiver(bluetoothReceiver, IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED))
        registerReceiver(
            screenReceiver,
            IntentFilter(Intent.ACTION_SCREEN_OFF).apply {
                addAction(Intent.ACTION_SCREEN_ON)
                addAction(Intent.ACTION_USER_PRESENT)
                addAction(Intent.ACTION_POWER_CONNECTED)
                addAction(Intent.ACTION_POWER_DISCONNECTED)
                addAction(PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED)
                addAction(Intent.ACTION_TIME_CHANGED)
            },
        )
        ContextCompat.registerReceiver(
            this,
            alarmReceiver,
            IntentFilter(ACTION_CHANGE),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
        val charging = getSystemService(BatteryManager::class.java).isCharging
        log("conditions: screenOn=${powerManager.isInteractive} doze=${powerManager.isDeviceIdleMode} charging=$charging")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!hasBluetoothPermissions()) {
            log("cannot start: Bluetooth permission missing")
            // Android ends the app when a permission is taken away, then restarts the service.
            if (shouldAlertLostPermission(intent == null, store?.state?.value)) {
                alert(dev.proximity.phone.R.string.broadcast_no_permission)
            }
            return stop(BroadcastState.NO_PERMISSION)
        }
        val store = store
        if (store == null) {
            log("cannot start: the saved state cannot be read")
            // A start from the UI must reach the foreground before the service may stop.
            enterForeground()
            alert(dev.proximity.phone.R.string.state_unreadable)
            return stop(BroadcastState.STOPPED)
        }
        store.expireAttempt(Instant.now())
        val action = intent?.action
        if (action == ACTION_START || action == ACTION_RESTORE) {
            log(if (action == ACTION_START) "start requested" else "restore requested")
            // Started with startForegroundService, so reach the foreground even to stop at once.
            if (!enterForegroundOrAlert()) return stop(BroadcastState.REFUSED)
            if (!hasSomethingToSend(store)) return stop(BroadcastState.STOPPED)
        } else {
            log("restarted by the system")
            if (!hasSomethingToSend(store)) return stop(BroadcastState.STOPPED)
            if (!enterForegroundOrAlert()) return stop(BroadcastState.REFUSED)
        }
        getSystemService(NotificationManager::class.java).cancel(ALERT_ID)
        // The server stays open across a new ID: an exchange may be in progress on it.
        if (gattServer == null) openBluetooth()
        refresh()
        return START_STICKY
    }

    private fun hasSomethingToSend(store: DeviceStore): Boolean {
        val state = store.state.value
        return store.attempt.value != null || (state.broadcastEnabled && state.onAir(Instant.now()) != null)
    }

    override fun onDestroy() {
        closeBluetooth()
        cancelAlarm()
        unregisterReceiver(alarmReceiver)
        unregisterReceiver(bluetoothReceiver)
        unregisterReceiver(screenReceiver)
        val keep = setOf(BroadcastState.NO_PERMISSION, BroadcastState.REFUSED)
        if (BroadcastState.current.value !in keep) {
            BroadcastState.current.value = BroadcastState.STOPPED
        }
        log("service destroyed")
        super.onDestroy()
    }

    private fun stop(state: BroadcastState): Int {
        closeBluetooth()
        cancelAlarm()
        BroadcastState.current.value = state
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
        return START_NOT_STICKY
    }

    private fun enterForegroundOrAlert(): Boolean {
        if (enterForeground()) return true
        alert(dev.proximity.phone.R.string.broadcast_refused)
        return false
    }

    private fun enterForeground(): Boolean = try {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            startForeground(
                NOTIFICATION_ID,
                notification(),
                ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE,
            )
        } else {
            startForeground(NOTIFICATION_ID, notification())
        }
        true
    } catch (e: RuntimeException) {
        // Android can refuse a restart from the background, or a permission can be gone.
        log("could not enter the foreground: ${e.javaClass.simpleName}")
        false
    }

    private fun openBluetooth() {
        handler.removeCallbacks(retry)
        val adapter = adapter
        if (adapter == null) {
            setState(BroadcastState.UNSUPPORTED)
            return
        }
        if (!adapter.isEnabled) {
            log("Bluetooth is off")
            setState(BroadcastState.BLUETOOTH_OFF)
            return
        }
        if (adapter.bluetoothLeAdvertiser == null) {
            log("this phone has no BLE advertiser")
            setState(BroadcastState.UNSUPPORTED)
            scheduleRetry()
            return
        }
        setState(BroadcastState.STARTING)
        stayAwake(SERVICE_ADDED_TIMEOUT_MILLIS)
        val server = StatusGattServer(this, handler, this)
        gattServer = server
        handler.postDelayed(serviceAddedTimeout, SERVICE_ADDED_TIMEOUT_MILLIS)
        val opened = runCatching { server.open() }.getOrDefault(false)
        if (!opened) gattFailed("could not open")
    }

    private fun closeBluetooth() {
        handler.removeCallbacks(retry)
        handler.removeCallbacks(serviceAddedTimeout)
        advertiser.stop()
        gattServer?.close()
        gattServer = null
        gattReady = false
        forgetExchange()
        BroadcastState.frame.value = null
        forgetFailures()
        releaseWakeLock()
    }

    private fun gattFailed(reason: String) {
        log("GATT server failed: $reason")
        handler.removeCallbacks(serviceAddedTimeout)
        gattServer?.close()
        gattServer = null
        gattReady = false
        forgetExchange()
        setState(BroadcastState.RETRYING)
        scheduleRetry()
    }

    override fun onServiceAdded(success: Boolean) {
        handler.removeCallbacks(serviceAddedTimeout)
        if (!success) return gattFailed("service was not added")
        log("GATT server ready")
        gattReady = true
        refresh()
    }

    private fun refresh(restart: Boolean = false) {
        val store = store ?: return
        val now = Instant.now()
        store.expireAttempt(now)
        followAttempt(store)
        if (!hasSomethingToSend(store)) {
            log("nothing to broadcast")
            stop(BroadcastState.STOPPED)
            return
        }
        scheduleChange(store, now)
        updateNotification()
        if (gattReady) broadcast(store, now, restart)
    }

    /** Keeps one exchange for the latest scan, and a finished one until it is replaced. */
    private fun followAttempt(store: DeviceStore) {
        val attempt = store.attempt.value
        if (attempt == null) {
            if (exchange?.isComplete != true) forgetExchange()
        } else if (attempt !== exchangeFor) {
            log("registering a scanned code")
            exchangeFor = attempt
            exchange = PairingExchange(
                attempt.deviceId,
                attempt.secret,
                complete = { keys, checkNumber ->
                    val saved = store.attempt.value === attempt &&
                        store.exchanged(attempt.deviceId, keys, checkNumber)
                    log(if (saved) "keys exchanged" else "could not save the new keys")
                    handler.post(changeDue)
                    saved
                },
                newFrame = {
                    log("starting the key exchange again with new keys")
                    handler.post(changeDue)
                },
            )
        }
    }

    private fun forgetExchange() {
        exchange = null
        exchangeFor = null
    }

    /** Puts the right frame on air. [restart] starts a new advertisement even if it is on. */
    private fun broadcast(store: DeviceStore, now: Instant, restart: Boolean) {
        val registering = exchange?.takeUnless { it.isComplete }
        val frame: UUID
        val what: String
        if (registering != null) {
            frame = registering.frame
            what = "the pairing frame"
        } else {
            val id = store.state.value.onAir(now) ?: return
            val key = store.identityKey(id)
            if (key == null) {
                // Waiting cannot bring back lost keys; the next code change looks again.
                log("no keys for the device ID, so nothing is broadcast")
                advertiser.stop()
                BroadcastState.frame.value = null
                releaseWakeLock()
                setState(BroadcastState.NO_KEYS)
                return
            }
            val slot = Frames.slot(now.epochSecond)
            val identity = Frames.identity(id, key, slot)
            if (identity == null) {
                log("the key could not be used for slot $slot")
                setState(stateAfterFailure(BroadcastState.RETRYING))
                scheduleRetry()
                return
            }
            frame = identity
            what = "the identity frame for slot $slot"
        }
        val changed = frame != BroadcastState.frame.value
        if (!changed && !restart && (advertiser.isActive || advertiser.isStarting)) return
        if (changed) log("broadcasting $what")
        BroadcastState.frame.value = frame
        if (!restart && advertiser.update(frame)) return
        start(frame)
    }

    private fun start(frame: UUID) {
        handler.removeCallbacks(retry)
        val bleAdvertiser = adapter?.bluetoothLeAdvertiser
        if (bleAdvertiser == null) {
            setState(BroadcastState.UNSUPPORTED)
            scheduleRetry()
            return
        }
        stayAwake(2 * Handover.START_TIMEOUT_MILLIS)
        try {
            advertiser.start(bleAdvertiser, frame)
        } catch (e: RuntimeException) {
            log("startAdvertising threw ${e.javaClass.simpleName}")
            setState(stateAfterFailure(BroadcastState.RETRYING))
            scheduleRetry()
        }
    }

    private fun onAdvertisingDataSet(status: Int) {
        if (status == AdvertisingSetCallback.ADVERTISE_SUCCESS) {
            log("advertising data changed")
            releaseWakeLock()
            setState(BroadcastState.ON)
        } else {
            log("changing the advertising data failed, code $status")
            if (gattReady) refresh(restart = true)
        }
    }

    /** Wakes at the next code change, or sooner when a registration reaches 3 minutes. */
    private fun scheduleChange(store: DeviceStore, now: Instant) {
        val millis = now.toEpochMilli()
        val slotMillis = Frames.SLOT_SECONDS * 1000
        val boundary = (Math.floorDiv(millis, slotMillis) + 1) * slotMillis
        val deadlines = listOfNotNull(store.attempt.value?.scannedAt, store.state.value.pending?.scannedAt)
            .map { Instant.parse(it).toEpochMilli() + DeviceState.ATTEMPT_MILLIS }
            .filter { it > millis }
        val at = (deadlines + boundary).min() + CHANGE_MARGIN_MILLIS
        val alarms = getSystemService(AlarmManager::class.java)
        // Exact alarms need no permission while the app is exempt from battery optimisation.
        val exact = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()
        try {
            if (exact) {
                alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarm)
            } else {
                alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarm)
            }
        } catch (_: SecurityException) {
            alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at, alarm)
        }
        // Also while awake, where this is the more punctual of the two.
        handler.removeCallbacks(changeDue)
        handler.postDelayed(changeDue, at - millis)
    }

    private fun cancelAlarm() {
        handler.removeCallbacks(changeDue)
        getSystemService(AlarmManager::class.java).cancel(alarm)
    }

    private fun onAdvertisingStarted() {
        retries.started()
        releaseWakeLock()
        log("advertising started")
        setState(BroadcastState.ON)
    }

    private fun onAdvertisingFailed(errorCode: Int) {
        log("advertising failed, code $errorCode")
        if (errorCode == AdvertisingSetCallback.ADVERTISE_FAILED_FEATURE_UNSUPPORTED) {
            releaseWakeLock()
            setState(stateAfterFailure(BroadcastState.UNSUPPORTED))
        } else {
            setState(stateAfterFailure(BroadcastState.RETRYING))
            scheduleRetry()
        }
    }

    /** An earlier advertisement may still be on air, and broadcasting must not look off then. */
    private fun stateAfterFailure(failed: BroadcastState) =
        if (advertiser.isActive) BroadcastState.ON else failed

    private fun scheduleRetry() {
        forgetFailuresIfRecovered()
        retries.failed()
        val delay = retries.nextDelayMillis()
        log("retrying in ${delay / 1000} s")
        handler.removeCallbacks(retry)
        stayAwake(delay)
        handler.postDelayed(retry, delay)
    }

    private fun stayAwake(waitMillis: Long) {
        forgetFailuresIfRecovered()
        val millis = awakeBudget.grant(waitMillis)
        if (millis > 0) wakeLock.acquire(millis)
    }

    private fun forgetFailuresIfRecovered() {
        if (retries.hasRecovered()) forgetFailures()
    }

    private fun forgetFailures() {
        retries.reset()
        awakeBudget.reset()
    }

    private fun releaseWakeLock() {
        if (wakeLock.isHeld) wakeLock.release()
    }

    override fun onStatusWrite(preparedWrite: Boolean, offset: Int, value: ByteArray): Int {
        val store = store ?: return GattError.UNLIKELY_ERROR
        val result = store.receive(preparedWrite, offset, value, utcNow())
        val locked = getSystemService(KeyguardManager::class.java).isKeyguardLocked
        val status = store.state.value.status.key
        log("status write length=${value.size} result=$result status=$status locked=$locked")
        // Sent after this response, since it may change the ID on air.
        handler.post(changeDue)
        return result
    }

    override fun pairing(): PairingExchange? = exchange

    override fun onConnected() = log("a BLE connection opened")

    override fun onDisconnected(peer: String) {
        log("a BLE connection ended; restarting advertising")
        exchange?.disconnected(peer)
        // A connection can silently end advertising, and Android offers no way to ask.
        if (gattReady) refresh(restart = true)
    }

    private fun setState(state: BroadcastState) {
        BroadcastState.current.value = state
        updateNotification()
    }

    private fun updateNotification() {
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification())
    }

    private fun notification(): Notification {
        val store = store
        val status = store?.state?.value?.shownStatus(store.attempt.value, Instant.now())
            ?: DeviceStatus.UNREGISTERED
        val needsAttention = status == DeviceStatus.REPLACED
        return Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(
                if (needsAttention) {
                    dev.proximity.phone.R.drawable.ic_warning
                } else {
                    dev.proximity.phone.R.drawable.ic_broadcast
                },
            )
            .setContentTitle(getString(statusTitle(status)))
            .setContentText(getString(broadcastText(BroadcastState.current.value)))
            .setContentIntent(openApp())
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .build()
    }

    private fun log(message: String) = EventLog.add(this, message)

    companion object {
        private const val ACTION_START = "dev.proximity.phone.START"
        private const val ACTION_RESTORE = "dev.proximity.phone.RESTORE"
        private const val WAKE_LOCK_TAG = "proximity:broadcast"
        private const val NOTIFICATION_ID = 1
        private const val SERVICE_ADDED_TIMEOUT_MILLIS = 5_000L
        private const val ACTION_CHANGE = "dev.proximity.phone.CHANGE"
        private const val CHANGE_AWAKE_MILLIS = 5_000L

        // Past the boundary, so that the new slot has certainly begun.
        private const val CHANGE_MARGIN_MILLIS = 250L

        fun start(context: Context) {
            // A service started this way must enter the foreground, which needs the permissions.
            if (!context.hasBluetoothPermissions()) {
                BroadcastState.current.value = BroadcastState.NO_PERMISSION
                return
            }
            context.startForegroundService(Intent(context, BroadcastService::class.java).setAction(ACTION_START))
        }

        /** For the reboot and update receivers, which have already checked that it should run. */
        fun restore(context: Context) {
            context.startForegroundService(Intent(context, BroadcastService::class.java).setAction(ACTION_RESTORE))
        }
    }
}
