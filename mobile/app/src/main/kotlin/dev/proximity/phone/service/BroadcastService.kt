package dev.proximity.phone.service

import android.annotation.SuppressLint
import android.app.KeyguardManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.bluetooth.BluetoothAdapter
import android.bluetooth.BluetoothManager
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
import dev.proximity.phone.protocol.StatusWrite
import dev.proximity.phone.state.EventLog
import dev.proximity.phone.state.StateStore
import dev.proximity.phone.state.Status
import dev.proximity.phone.state.utcNow
import dev.proximity.phone.ui.MainActivity
import dev.proximity.phone.ui.broadcastText
import dev.proximity.phone.ui.statusTitle

/** Foreground service that owns the advertiser and the GATT server (section 8). */
@SuppressLint("MissingPermission") // Checked in onStartCommand before any Bluetooth call.
class BroadcastService : Service(), StatusGattServer.Listener {
    private val handler = Handler(Looper.getMainLooper())
    private val retries = RetrySchedule(SystemClock::elapsedRealtime)
    private val awakeBudget = AwakeBudget(SystemClock::elapsedRealtime)
    private val wakeLock by lazy {
        powerManager.newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, WAKE_LOCK_TAG)
            .apply { setReferenceCounted(false) }
    }
    private val advertiser = Advertiser(handler, ::onAdvertisingStarted, ::onAdvertisingFailed)
    private var gattServer: StatusGattServer? = null
    private var gattReady = false
    private var onAirId: String? = null

    private val retry = Runnable {
        if (gattReady) startAdvertising() else openBluetooth()
    }
    private val serviceAddedTimeout = Runnable { gattFailed("no onServiceAdded") }

    private val store: StateStore?
        get() = StateStore.get(this)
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

    // Only logged, as evidence of the phone's condition during a hardware test.
    private val screenReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            when (intent.action) {
                Intent.ACTION_SCREEN_OFF -> log("screen off")
                Intent.ACTION_SCREEN_ON -> log("screen on")
                Intent.ACTION_USER_PRESENT -> log("unlocked")
                Intent.ACTION_POWER_CONNECTED -> log("power connected")
                Intent.ACTION_POWER_DISCONNECTED -> log("power disconnected")
                PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED -> log("doze=${powerManager.isDeviceIdleMode}")
            }
        }
    }

    private val powerManager: PowerManager
        get() = getSystemService(PowerManager::class.java)

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onCreate() {
        super.onCreate()
        log("app version ${packageManager.getPackageInfo(packageName, 0).versionName}")
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(
                CHANNEL_ID,
                getString(dev.proximity.phone.R.string.channel_name),
                NotificationManager.IMPORTANCE_LOW,
            ),
        )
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
            },
        )
        val charging = getSystemService(BatteryManager::class.java).isCharging
        log("conditions: screenOn=${powerManager.isInteractive} doze=${powerManager.isDeviceIdleMode} charging=$charging")
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == ACTION_STOP) {
            log("stopped by the user")
            val disable = { store?.update { it.copy(broadcastEnabled = false) } == true }
            if (disable() || disable()) {
                getSystemService(NotificationManager::class.java).cancel(ALERT_ID)
            } else {
                log("could not save that broadcasting is stopped")
                alert(dev.proximity.phone.R.string.stop_not_saved)
            }
            return stop(BroadcastState.STOPPED)
        }
        if (!hasBluetoothPermissions()) {
            log("cannot start: Bluetooth permission missing")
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
        val state = store.state.value
        if (intent?.action == ACTION_START) {
            log("start requested")
            // A start from the UI must reach the foreground, even if it then stops at once.
            if (!enterForegroundOrAlert()) return stop(BroadcastState.REFUSED)
            if (state.deviceId == null) return stop(BroadcastState.STOPPED)
            if (!store.update { it.copy(broadcastEnabled = true) }) {
                log("could not save the state; a restart will not resume broadcasting")
            }
        } else {
            log("restarted by the system")
            if (!state.broadcastEnabled || state.deviceId == null) return stop(BroadcastState.STOPPED)
            if (!enterForegroundOrAlert()) return stop(BroadcastState.REFUSED)
        }
        getSystemService(NotificationManager::class.java).cancel(ALERT_ID)
        // A new ID replaces the whole session, so nothing meant for the old one can arrive.
        if (gattServer != null && onAirId != store.state.value.deviceId) {
            log("the device ID changed")
            closeBluetooth()
        }
        if (gattServer == null) openBluetooth()
        return START_STICKY
    }

    override fun onDestroy() {
        closeBluetooth()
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
        BroadcastState.current.value = state
        stopForeground(STOP_FOREGROUND_REMOVE)
        stopSelf()
        return START_NOT_STICKY
    }

    private fun enterForegroundOrAlert(): Boolean {
        if (enterForeground()) return true
        // broadcastEnabled stays true: the user did not ask for this.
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

    /** An ordinary notification, which outlives the service. Tapping it opens the app. */
    private fun alert(title: Int) {
        val alert = Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(dev.proximity.phone.R.drawable.ic_warning)
            .setContentTitle(getString(title))
            .setContentIntent(openApp())
            .setAutoCancel(true)
            .build()
        getSystemService(NotificationManager::class.java).notify(ALERT_ID, alert)
    }

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        this,
        0,
        Intent(this, MainActivity::class.java),
        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
    )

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
        onAirId = store?.state?.value?.deviceId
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
        forgetFailures()
        releaseWakeLock()
    }

    private fun gattFailed(reason: String) {
        log("GATT server failed: $reason")
        handler.removeCallbacks(serviceAddedTimeout)
        gattServer?.close()
        gattServer = null
        gattReady = false
        setState(BroadcastState.RETRYING)
        scheduleRetry()
    }

    override fun onServiceAdded(success: Boolean) {
        handler.removeCallbacks(serviceAddedTimeout)
        if (!success) return gattFailed("service was not added")
        log("GATT server ready")
        gattReady = true
        startAdvertising()
    }

    private fun startAdvertising() {
        handler.removeCallbacks(retry)
        val bleAdvertiser = adapter?.bluetoothLeAdvertiser
        if (bleAdvertiser == null) {
            setState(BroadcastState.UNSUPPORTED)
            scheduleRetry()
            return
        }
        val frame = store?.state?.value?.frame() ?: return
        stayAwake(2 * Handover.START_TIMEOUT_MILLIS)
        try {
            advertiser.start(bleAdvertiser, frame)
        } catch (e: RuntimeException) {
            log("startAdvertising threw ${e.javaClass.simpleName}")
            setState(stateAfterFailure(BroadcastState.RETRYING))
            scheduleRetry()
        }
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

    override fun onStatusWrite(write: StatusWrite, value: ByteArray): Boolean {
        val hex = value.take(8).joinToString("") { "%02x".format(it) }
        val locked = getSystemService(KeyguardManager::class.java).isKeyguardLocked
        val screenOn = powerManager.isInteractive
        log("status write value=$hex length=${value.size} result=$write locked=$locked screenOn=$screenOn")
        if (write !is StatusWrite.Accepted) return true
        val store = store ?: return false
        if (!store.state.value.acceptsStatusFor(onAirId)) {
            log("status ignored: it was not sent for the stored ID")
            return true
        }
        if (!store.update { it.withStatus(write.status, utcNow()) }) {
            log("could not save the status")
            return false
        }
        updateNotification()
        return true
    }

    override fun onConnected() = log("a BLE connection opened")

    override fun onDisconnected() {
        log("a BLE connection ended; restarting advertising")
        // A connection can silently end advertising, and Android offers no way to ask.
        if (gattReady) startAdvertising()
    }

    private fun setState(state: BroadcastState) {
        BroadcastState.current.value = state
        updateNotification()
    }

    private fun updateNotification() {
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, notification())
    }

    private fun notification(): Notification {
        val status = store?.state?.value?.status ?: Status.UNREGISTERED
        val needsAttention = status == Status.CONFLICT || status == Status.REPLACED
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
        private const val ACTION_STOP = "dev.proximity.phone.STOP"
        private const val CHANNEL_ID = "broadcast"
        private const val WAKE_LOCK_TAG = "proximity:broadcast"
        private const val NOTIFICATION_ID = 1
        private const val ALERT_ID = 2
        private const val SERVICE_ADDED_TIMEOUT_MILLIS = 5_000L

        fun start(context: Context) {
            // A service started this way must enter the foreground, which needs the permissions.
            if (!context.hasBluetoothPermissions()) {
                BroadcastState.current.value = BroadcastState.NO_PERMISSION
                return
            }
            context.startForegroundService(Intent(context, BroadcastService::class.java).setAction(ACTION_START))
        }

        /** Call only while the app is on screen. */
        fun stop(context: Context) {
            context.startService(Intent(context, BroadcastService::class.java).setAction(ACTION_STOP))
        }
    }
}
