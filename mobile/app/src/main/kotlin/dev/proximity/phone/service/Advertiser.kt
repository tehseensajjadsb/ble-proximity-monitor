package dev.proximity.phone.service

import android.annotation.SuppressLint
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertisingSet
import android.bluetooth.le.AdvertisingSetCallback
import android.bluetooth.le.AdvertisingSetParameters
import android.bluetooth.le.BluetoothLeAdvertiser
import android.os.Handler
import android.os.ParcelUuid
import java.util.UUID

/** One legacy advertisement. All calls are on the main thread, and callbacks are sent to it. */
@SuppressLint("MissingPermission") // The service checks permissions before using this.
class Advertiser(
    handler: Handler,
    onStarted: () -> Unit,
    onFailed: (errorCode: Int) -> Unit,
) {
    private class Running(val advertiser: BluetoothLeAdvertiser) {
        lateinit var callback: AdvertisingSetCallback
    }

    private var target: Pair<BluetoothLeAdvertiser, UUID>? = null

    private val handover = Handover(
        object : Handover.Radio<Running> {
            override fun start(result: (Running, Int?) -> Unit): Running {
                val (advertiser, frame) = checkNotNull(target)
                val running = Running(advertiser)
                // A new callback each time, so that two attempts can be told apart.
                running.callback = object : AdvertisingSetCallback() {
                    override fun onAdvertisingSetStarted(set: AdvertisingSet?, txPower: Int, status: Int) {
                        result(running, status.takeIf { it != ADVERTISE_SUCCESS })
                    }

                    // Only the newer advertising API reports this.
                    override fun onAdvertisingEnabled(set: AdvertisingSet?, enable: Boolean, status: Int) {
                        if (!enable || status != ADVERTISE_SUCCESS) result(running, Handover.LOST)
                    }
                }
                advertiser.startAdvertisingSet(
                    parameters(), data(frame), null, null, null, running.callback, handler,
                )
                return running
            }

            override fun stop(handle: Running) {
                // Throws if Bluetooth has already gone off, when there is nothing left to stop.
                runCatching { handle.advertiser.stopAdvertisingSet(handle.callback) }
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

    /**
     * The legacy form of section 8's settings: balanced mode is a 250 ms interval, medium power
     * is the same level, and there is no time limit.
     */
    private fun parameters() = AdvertisingSetParameters.Builder()
        .setLegacyMode(true)
        .setConnectable(true)
        .setScannable(true) // A connectable legacy advertisement must also be scannable.
        .setInterval(AdvertisingSetParameters.INTERVAL_MEDIUM)
        .setTxPowerLevel(AdvertisingSetParameters.TX_POWER_MEDIUM)
        .build()

    private fun data(frame: UUID) = AdvertiseData.Builder()
        .addServiceUuid(ParcelUuid(frame))
        .setIncludeDeviceName(false)
        .setIncludeTxPowerLevel(false)
        .build()
}
