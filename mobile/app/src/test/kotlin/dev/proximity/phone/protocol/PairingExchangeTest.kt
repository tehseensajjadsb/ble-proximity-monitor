package dev.proximity.phone.protocol

import java.security.interfaces.ECPublicKey
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class PairingExchangeTest {
    private val id = "7f3c9a524b1e"
    private val secret = ByteArray(16) { it.toByte() }
    private val numbers = mutableListOf<String>()
    private var saves = true
    private var newFrames = 0
    private var made = 0
    private val masterBytes = P256.encode(P256.newKeyPair().public as ECPublicKey)

    private val exchange = PairingExchange(
        id,
        secret,
        complete = { _, number -> saves.also { if (it) numbers += number } },
        newFrame = { newFrames++ },
        newRandom = { ByteArray(16) { (++made).toByte() } },
    )

    /** The whole value, read as a desktop does: part by part until a short one. */
    private fun readAll(peer: String, mtu: Int = 23): ByteArray {
        var value = ByteArray(0)
        do {
            val reply = exchange.read(peer, value.size, mtu)
            assertEquals(GattError.SUCCESS, reply.error)
            value += reply.value!!
        } while (reply.value!!.size == mtu - 1)
        return value
    }

    /** What the desktop writes after reading C. */
    private fun masterWrite(commit: ByteArray) = masterBytes + hmac(
        secret,
        ascii("proximity/2 master") + Frames.idBytes(id) + commit + masterBytes,
    ).copyOf(16)

    private fun writeInParts(peer: String, value: ByteArray, part: Int = 18): Int {
        var offset = 0
        while (offset < value.size) {
            val chunk = value.copyOfRange(offset, minOf(value.size, offset + part))
            val reply = exchange.prepare(peer, offset, chunk)
            if (reply.error != GattError.SUCCESS) return reply.error
            assertArrayEquals(chunk, reply.value)
            offset += chunk.size
        }
        return exchange.execute(peer, true).error
    }

    @Test
    fun aWholeExchangeInPartsSavesTheKeysAtTheLastByte() {
        val commit = readAll("a")
        assertEquals(32, commit.size)
        assertEquals(GattError.SUCCESS, writeInParts("a", masterWrite(commit)))
        var offset = 0
        while (offset + 22 < 96) {
            offset += exchange.read("a", offset, 23).value!!.size
            assertFalse(exchange.isComplete)
        }
        assertTrue(numbers.isEmpty())
        offset += exchange.read("a", offset, 23).value!!.size
        assertEquals(96, offset)
        assertTrue(exchange.isComplete)
        assertEquals(6, numbers.single().length)
    }

    @Test
    fun theFrameCarriesTheStartOfC() {
        assertEquals(Frames.pairing(id, readAll("a")), exchange.frame)
    }

    @Test
    fun oneWriteWithALargePacketAndOneRead() {
        val commit = exchange.read("a", 0, 185).value!!
        assertEquals(GattError.SUCCESS, exchange.write("a", 0, masterWrite(commit)).error)
        assertEquals(96, exchange.read("a", 0, 185).value!!.size)
        assertTrue(exchange.isComplete)
    }

    /** The empty read that ends a value of exactly whole parts must not be refused. */
    @Test
    fun aReadPastTheLastByteStillAnswers() {
        exchange.write("a", 0, masterWrite(readAll("a")))
        assertEquals(96, readAll("a", mtu = 33).size)
        val reply = exchange.read("a", 96, 33)
        assertEquals(GattError.SUCCESS, reply.error)
        assertEquals(0, reply.value!!.size)
        assertEquals(GattError.INVALID_OFFSET, exchange.read("a", 97, 33).error)
    }

    @Test
    fun aDroppedLinkStartsAgainWithNewKeys() {
        val commit = readAll("a")
        exchange.write("a", 0, masterWrite(commit))
        exchange.read("a", 0, 23)
        exchange.disconnected("a")
        assertEquals(1, newFrames)
        assertFalse(exchange.isComplete)
        assertTrue(numbers.isEmpty())
        val next = readAll("a")
        assertNotEquals(commit.toList(), next.toList())
        assertEquals(GattError.SUCCESS, exchange.write("a", 0, masterWrite(next)).error)
    }

    @Test
    fun aSecondConnectionDoesNotDisturbTheFirst() {
        val commit = readAll("a")
        exchange.write("a", 0, masterWrite(commit))
        val start = exchange.read("a", 0, 23).value!!

        assertArrayEquals(commit, readAll("b"))
        for (write in listOf(masterWrite(commit), ByteArray(80), ByteArray(3))) {
            assertEquals(GattError.WRITE_NOT_PERMITTED, exchange.write("b", 0, write).error)
        }
        assertEquals(GattError.WRITE_NOT_PERMITTED, exchange.prepare("b", 0, ByteArray(18)).error)
        exchange.disconnected("b")

        assertArrayEquals(start, exchange.read("a", 0, 23).value)
        assertEquals(0, newFrames)
        readAll("a")
        assertTrue(exchange.isComplete)
    }

    @Test
    fun aWrongTagIsRefusedRevealsNothingAndMakesNewKeys() {
        val commit = readAll("a")
        val write = masterWrite(commit).also { it[79] = (it[79] + 1).toByte() }
        assertEquals(GattError.WRITE_NOT_PERMITTED, exchange.write("a", 0, write).error)
        assertEquals(1, newFrames)
        val next = readAll("a")
        assertEquals(32, next.size)
        assertNotEquals(commit.toList(), next.toList())
    }

    @Test
    fun badShapesAreRefusedWithoutUsingTheKeys() {
        val commit = readAll("a")
        assertEquals(GattError.INVALID_ATTRIBUTE_LENGTH, exchange.write("a", 0, ByteArray(79)).error)
        assertEquals(GattError.INVALID_OFFSET, exchange.write("a", 1, ByteArray(80)).error)
        assertEquals(GattError.INVALID_OFFSET, exchange.prepare("a", 4, ByteArray(4)).error)
        assertEquals(GattError.INVALID_ATTRIBUTE_LENGTH, exchange.prepare("a", 0, ByteArray(81)).error)
        assertEquals(GattError.REQUEST_NOT_SUPPORTED, exchange.execute("a", true).error)
        exchange.prepare("a", 0, ByteArray(18))
        assertEquals(GattError.SUCCESS, exchange.execute("a", false).error)
        assertEquals(0, newFrames)
        assertEquals(GattError.SUCCESS, exchange.write("a", 0, masterWrite(commit)).error)
    }

    @Test
    fun keysThatCannotBeSavedMeanNoNumberAndAFreshStart() {
        saves = false
        exchange.write("a", 0, masterWrite(readAll("a")))
        assertEquals(GattError.UNLIKELY_ERROR, exchange.read("a", 0, 185).error)
        assertFalse(exchange.isComplete)
        assertEquals(1, newFrames)
    }

    @Test
    fun aFinishedExchangeTakesNothingMore() {
        val commit = readAll("a")
        exchange.write("a", 0, masterWrite(commit))
        readAll("a")
        assertEquals(GattError.READ_NOT_PERMITTED, exchange.read("b", 0, 23).error)
        exchange.disconnected("a")
        assertEquals(0, newFrames)
        assertEquals(GattError.READ_NOT_PERMITTED, exchange.read("a", 0, 23).error)
        assertEquals(GattError.WRITE_NOT_PERMITTED, exchange.write("b", 0, masterWrite(commit)).error)
        assertEquals(1, numbers.size)
    }
}
