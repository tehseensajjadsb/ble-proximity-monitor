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
import dev.proximity.phone.protocol.PairingExchange
import dev.proximity.phone.protocol.Protocol
import dev.proximity.phone.protocol.Reply

/**
 * The GATT server of sections 4.5 and 4.6. Android calls back on its own threads, so every callback is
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
         * A write to the status characteristic. Must save an accepted status before returning
         * the ATT result, which is sent afterwards.
         */
        fun onStatusWrite(preparedWrite: Boolean, offset: Int, value: ByteArray): Int

        /** Null unless a scanned code is being registered. */
        fun pairing(): PairingExchange?

        fun onConnected()

        fun onDisconnected(peer: String)
    }

    private var server: BluetoothGattServer? = null

    // What each connection has agreed to; 23 until it says otherwise.
    private val mtus = HashMap<String, Int>()

    private val callback = object : BluetoothGattServerCallback() {
        override fun onServiceAdded(status: Int, service: BluetoothGattService) = whileOpen {
            listener.onServiceAdded(status == BluetoothGatt.GATT_SUCCESS)
        }

        override fun onConnectionStateChange(device: BluetoothDevice, status: Int, newState: Int) = whileOpen {
            when (newState) {
                BluetoothProfile.STATE_CONNECTED -> listener.onConnected()
                BluetoothProfile.STATE_DISCONNECTED -> {
                    mtus.remove(device.address)
                    listener.onDisconnected(device.address)
                }
            }
        }

        override fun onMtuChanged(device: BluetoothDevice, mtu: Int) = whileOpen {
            mtus[device.address] = mtu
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
                val reply = when (characteristic.uuid) {
                    Protocol.STATUS_CHARACTERISTIC_UUID ->
                        Reply(listener.onStatusWrite(preparedWrite, offset, bytes))
                    Protocol.PAIR_CHARACTERISTIC_UUID -> listener.pairing()?.let {
                        if (preparedWrite) {
                            it.prepare(device.address, offset, bytes)
                        } else {
                            it.write(device.address, offset, bytes)
                        }
                    } ?: Reply(GattError.WRITE_NOT_PERMITTED)
                    else -> Reply(GattError.WRITE_NOT_PERMITTED)
                }
                if (responseNeeded) respond(device, requestId, reply, offset)
            }
        }

        override fun onCharacteristicReadRequest(
            device: BluetoothDevice,
            requestId: Int,
            offset: Int,
            characteristic: BluetoothGattCharacteristic,
        ) = whileOpen {
            val exchange = listener.pairing().takeIf { characteristic.uuid == Protocol.PAIR_CHARACTERISTIC_UUID }
            val reply = exchange?.read(device.address, offset, mtus[device.address] ?: DEFAULT_MTU)
                ?: Reply(GattError.READ_NOT_PERMITTED)
            respond(device, requestId, reply, offset)
        }

        override fun onExecuteWrite(device: BluetoothDevice, requestId: Int, execute: Boolean) = whileOpen {
            val reply = listener.pairing()?.execute(device.address, execute)
                ?: Reply(GattError.REQUEST_NOT_SUPPORTED)
            respond(device, requestId, reply, 0)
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
        service.addCharacteristic(
            BluetoothGattCharacteristic(
                Protocol.PAIR_CHARACTERISTIC_UUID,
                BluetoothGattCharacteristic.PROPERTY_READ or BluetoothGattCharacteristic.PROPERTY_WRITE,
                BluetoothGattCharacteristic.PERMISSION_READ or BluetoothGattCharacteristic.PERMISSION_WRITE,
            ),
        )
        return opened.addService(service)
    }

    fun close() {
        val closing = server ?: return
        server = null
        runCatching { closing.close() }
    }

    private fun respond(device: BluetoothDevice, requestId: Int, reply: Reply, offset: Int) {
        runCatching { server?.sendResponse(device, requestId, reply.error, offset, reply.value) }
    }

    private fun whileOpen(action: () -> Unit) {
        handler.post { if (server != null) action() }
    }

    private companion object {
        const val DEFAULT_MTU = 23
    }
}
