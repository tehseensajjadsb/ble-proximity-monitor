package dev.proximity.phone.service

import android.annotation.SuppressLint
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.BluetoothLeAdvertiser
import android.os.Handler
import android.os.ParcelUuid
import java.util.UUID

/** One legacy advertisement. All calls and callbacks are on the main thread. */
@SuppressLint("MissingPermission") // The service checks permissions before using this.
class Advertiser(
    handler: Handler,
    onStarted: () -> Unit,
    onFailed: (errorCode: Int) -> Unit,
) {
    private class Running(val advertiser: BluetoothLeAdvertiser) {
        lateinit var callback: AdvertiseCallback
    }

    private var target: Pair<BluetoothLeAdvertiser, UUID>? = null

    private val handover = Handover(
        object : Handover.Radio<Running> {
            override fun start(result: (Running, Int?) -> Unit): Running {
                val (advertiser, frame) = checkNotNull(target)
                val running = Running(advertiser)
                // A new callback each time, so that two attempts can be told apart.
                running.callback = object : AdvertiseCallback() {
                    override fun onStartSuccess(settingsInEffect: AdvertiseSettings) {
                        handler.post { result(running, null) }
                    }

                    override fun onStartFailure(errorCode: Int) {
                        handler.post { result(running, errorCode) }
                    }
                }
                advertiser.startAdvertising(settings(), data(frame), running.callback)
                return running
            }

            override fun stop(handle: Running) {
                // Throws if Bluetooth has already gone off, when there is nothing left to stop.
                runCatching { handle.advertiser.stopAdvertising(handle.callback) }
            }
        },
        object : Handover.Timer {
            override fun schedule(delayMillis: Long, action: Runnable) {
                handler.postDelayed(action, delayMillis)
            }

            override fun cancel(action: Runnable) = handler.removeCallbacks(action)
        },
        onStarted,
        onFailed,
    )

    /**
     * Replaces anything already running, which stays on air until the new one has started.
     * Throws if the Bluetooth stack refuses the call.
     */
    fun start(advertiser: BluetoothLeAdvertiser, frame: UUID) {
        target = advertiser to frame
        handover.start()
    }

    fun stop() = handover.stop()

    val isActive: Boolean get() = handover.isActive

    private fun settings() = AdvertiseSettings.Builder()
        .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_BALANCED)
        .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_MEDIUM)
        .setConnectable(true)
        .setTimeout(0)
        .build()

    private fun data(frame: UUID) = AdvertiseData.Builder()
        .addServiceUuid(ParcelUuid(frame))
        .setIncludeDeviceName(false)
        .setIncludeTxPowerLevel(false)
        .build()
}
