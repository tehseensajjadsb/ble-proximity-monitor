package dev.proximity.phone.protocol

import java.security.KeyPair
import java.security.SecureRandom
import java.util.UUID

/** The answer to one request on the pairing characteristic. */
class Reply(val error: Int, val value: ByteArray? = null)

/**
 * The pairing characteristic for one scanned code (section 4.5): what to broadcast, and how to
 * answer reads and writes from any number of connections. A [peer] names one connection.
 * Not thread safe; use from one thread.
 *
 * Each set of keys takes one write. New ones are made after a wrong tag, and when the connection
 * that made the write ends before it has read the whole answer.
 */
class PairingExchange(
    private val deviceId: String,
    private val secret: ByteArray,
    /** Saves the keys. False means the number must not be shown, so the exchange starts again. */
    private val complete: (DeviceKeys, checkNumber: String) -> Boolean,
    private val newFrame: () -> Unit,
    private val newKeyPair: () -> KeyPair = P256::newKeyPair,
    private val newRandom: () -> ByteArray = {
        ByteArray(Pairing.RANDOM_LENGTH).also { SecureRandom().nextBytes(it) }
    },
) {
    private var pairing = next()
    private var answered: String? = null
    private var result: PairingResult? = null
    private val queued = HashMap<String, ByteArray>()

    /** True once the last byte of the answer has been read and the keys saved (step 7). */
    var isComplete = false
        private set

    val frame: UUID get() = Frames.pairing(deviceId, pairing.commit)

    /** One part of a read. [mtu] is this connection's, and decides how much fits. */
    fun read(peer: String, offset: Int, mtu: Int): Reply {
        val mine = result?.takeIf { peer == answered }
        if (mine == null && isComplete) return Reply(GattError.READ_NOT_PERMITTED)
        val value = mine?.value ?: pairing.commit
        if (offset !in 0..value.size) return Reply(GattError.INVALID_OFFSET)
        // Sent in parts that fit, so that it is known when the end has gone out.
        val part = value.copyOfRange(offset, minOf(value.size, offset + mtu - 1))
        if (mine != null && !isComplete && offset + part.size == value.size) {
            if (!complete(mine.keys, mine.checkNumber)) {
                restart()
                return Reply(GattError.UNLIKELY_ERROR)
            }
            isComplete = true
        }
        return Reply(GattError.SUCCESS, part)
    }

    /** A write that fits in one packet. */
    fun write(peer: String, offset: Int, value: ByteArray): Reply =
        Reply(if (offset != 0) GattError.INVALID_OFFSET else take(peer, value))

    /** One part of a long write. The answer echoes it. */
    fun prepare(peer: String, offset: Int, value: ByteArray): Reply {
        if (isComplete || answered != null) return Reply(GattError.WRITE_NOT_PERMITTED)
        val held = queued[peer] ?: ByteArray(0)
        if (offset != held.size) return Reply(GattError.INVALID_OFFSET)
        if (held.size + value.size > Pairing.MASTER_WRITE_LENGTH) {
            return Reply(GattError.INVALID_ATTRIBUTE_LENGTH)
        }
        queued[peer] = held + value
        return Reply(GattError.SUCCESS, value)
    }

    /** The end of a long write: carry it out, or with [run] false forget it. */
    fun execute(peer: String, run: Boolean): Reply {
        val value = queued.remove(peer) ?: return Reply(GattError.REQUEST_NOT_SUPPORTED)
        return Reply(if (run) take(peer, value) else GattError.SUCCESS)
    }

    fun disconnected(peer: String) {
        queued.remove(peer)
        if (peer != answered) return
        if (isComplete) result = null else restart()
    }

    private fun take(peer: String, value: ByteArray): Int {
        // One answer for these keys, whoever asks again.
        if (isComplete || answered != null) return GattError.WRITE_NOT_PERMITTED
        if (value.size != Pairing.MASTER_WRITE_LENGTH) return GattError.INVALID_ATTRIBUTE_LENGTH
        val accepted = pairing.accept(value)
        if (accepted == null) {
            restart()
            return GattError.WRITE_NOT_PERMITTED
        }
        answered = peer
        result = accepted
        return GattError.SUCCESS
    }

    private fun next() = Pairing(deviceId, secret, newKeyPair(), newRandom())

    private fun restart() {
        pairing = next()
        answered = null
        result = null
        newFrame()
    }
}
