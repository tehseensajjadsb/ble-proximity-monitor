package dev.proximity.phone.service

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattServer
import android.bluetooth.BluetoothGattServerCallback
import android.bluetooth.BluetoothGattService
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.content.Context
import android.os.Handler
import dev.proximity.phone.protocol.GattError
import dev.proximity.phone.protocol.Protocol
import dev.proximity.phone.protocol.StatusWrite

/**
 * The GATT server of section 4.5. Android calls back on its own threads, so every callback is
 * moved to [handler], and ignored once [close] has been called.
 */
@SuppressLint("MissingPermission") // The service checks permissions before using this.
class StatusGattServer(
    private val context: Context,
    private val handler: Handler,
    private val listener: Listener,
) {
    interface Listener {
        fun onServiceAdded(success: Boolean)

        /**
         * Must save an accepted status before returning; the response is sent afterwards.
         * Returns false if it could not be saved.
         */
        fun onStatusWrite(write: StatusWrite, value: ByteArray): Boolean

        fun onConnected()

        fun onDisconnected()
    }

    private var server: BluetoothGattServer? = null

    private val callback = object : BluetoothGattServerCallback() {
        override fun onServiceAdded(status: Int, service: BluetoothGattService) = whileOpen {
            listener.onServiceAdded(status == BluetoothGatt.GATT_SUCCESS)
        }

        override fun onConnectionStateChange(device: BluetoothDevice, status: Int, newState: Int) = whileOpen {
            when (newState) {
                BluetoothProfile.STATE_CONNECTED -> listener.onConnected()
                BluetoothProfile.STATE_DISCONNECTED -> listener.onDisconnected()
            }
        }

        override fun onCharacteristicWriteRequest(
            device: BluetoothDevice,
            requestId: Int,
            characteristic: BluetoothGattCharacteristic,
            preparedWrite: Boolean,
            responseNeeded: Boolean,
            offset: Int,
            value: ByteArray?,
        ) {
            val bytes = value?.copyOf() ?: ByteArray(0)
            whileOpen {
                val error = if (characteristic.uuid != Protocol.STATUS_CHARACTERISTIC_UUID) {
                    GattError.WRITE_NOT_PERMITTED
                } else {
                    val write = StatusWrite.evaluate(preparedWrite, offset, bytes)
                    val saved = listener.onStatusWrite(write, bytes)
                    (write as? StatusWrite.Rejected)?.error
                        ?: if (saved) GattError.SUCCESS else GattError.UNLIKELY_ERROR
                }
                if (responseNeeded) respond(device, requestId, error, offset)
            }
        }

        override fun onCharacteristicReadRequest(
            device: BluetoothDevice,
            requestId: Int,
            offset: Int,
            characteristic: BluetoothGattCharacteristic,
        ) = whileOpen { respond(device, requestId, GattError.READ_NOT_PERMITTED, offset) }

        override fun onExecuteWrite(device: BluetoothDevice, requestId: Int, execute: Boolean) = whileOpen {
            respond(device, requestId, GattError.REQUEST_NOT_SUPPORTED, 0)
        }
    }

    /** Returns false if the server could not be opened. Success arrives in [Listener.onServiceAdded]. */
    fun open(): Boolean {
        val manager = context.getSystemService(BluetoothManager::class.java)
        val opened = manager.openGattServer(context, callback) ?: return false
        server = opened
        val service = BluetoothGattService(
            Protocol.STATUS_SERVICE_UUID,
            BluetoothGattService.SERVICE_TYPE_PRIMARY,
        )
        service.addCharacteristic(
            BluetoothGattCharacteristic(
                Protocol.STATUS_CHARACTERISTIC_UUID,
                BluetoothGattCharacteristic.PROPERTY_WRITE,
                BluetoothGattCharacteristic.PERMISSION_WRITE,
            ),
        )
        return opened.addService(service)
    }

    fun close() {
        val closing = server ?: return
        server = null
        runCatching { closing.close() }
    }

    private fun respond(device: BluetoothDevice, requestId: Int, error: Int, offset: Int) {
        runCatching { server?.sendResponse(device, requestId, error, offset, null) }
    }

    private fun whileOpen(action: () -> Unit) {
        handler.post { if (server != null) action() }
    }
}
