package dev.proximity.phone.service

import android.annotation.SuppressLint
import android.bluetooth.le.AdvertiseCallback
import android.bluetooth.le.AdvertiseData
import android.bluetooth.le.AdvertiseSettings
import android.bluetooth.le.BluetoothLeAdvertiser
import android.os.ParcelUuid
import java.util.UUID

/** One legacy advertisement. All calls and callbacks are on the main thread. */
@SuppressLint("MissingPermission") // The service checks permissions before using this.
class Advertiser(
    private val onStarted: () -> Unit,
    private val onFailed: (errorCode: Int) -> Unit,
) {
    private var active: Pair<BluetoothLeAdvertiser, AdvertiseCallback>? = null

    /** Stops anything already running first. Throws if the Bluetooth stack refuses the call. */
    fun start(advertiser: BluetoothLeAdvertiser, frame: UUID) {
        stop()
        // A new callback each time, so a late result from an earlier attempt can be told apart.
        val callback = object : AdvertiseCallback() {
            override fun onStartSuccess(settingsInEffect: AdvertiseSettings) {
                if (active?.second === this) onStarted()
            }

            override fun onStartFailure(errorCode: Int) {
                if (active?.second === this) {
                    active = null
                    onFailed(errorCode)
                }
            }
        }
        val settings = AdvertiseSettings.Builder()
            .setAdvertiseMode(AdvertiseSettings.ADVERTISE_MODE_BALANCED)
            .setTxPowerLevel(AdvertiseSettings.ADVERTISE_TX_POWER_MEDIUM)
            .setConnectable(true)
            .setTimeout(0)
            .build()
        val data = AdvertiseData.Builder()
            .addServiceUuid(ParcelUuid(frame))
            .setIncludeDeviceName(false)
            .setIncludeTxPowerLevel(false)
            .build()
        active = advertiser to callback
        advertiser.startAdvertising(settings, data, callback)
    }

    fun stop() {
        val (advertiser, callback) = active ?: return
        active = null
        // Throws if Bluetooth has already gone off, when there is nothing left to stop.
        runCatching { advertiser.stopAdvertising(callback) }
    }
}
