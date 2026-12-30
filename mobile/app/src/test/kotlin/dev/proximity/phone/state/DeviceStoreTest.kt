package dev.proximity.phone.state

import dev.proximity.phone.protocol.DeviceKeys
import dev.proximity.phone.protocol.GattError
import dev.proximity.phone.protocol.Hmac
import java.io.FileNotFoundException
import java.io.IOException
import java.nio.ByteBuffer
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class DeviceStoreTest {
    private class FakeFile(var content: String? = null) : StateFile {
        var readError: IOException? = null
        var writeFails = false

        override fun read(): ByteArray {
            readError?.let { throw it }
            return content?.encodeToByteArray() ?: throw FileNotFoundException()
        }

        override fun write(bytes: ByteArray) {
            if (writeFails) throw IOException("disk full")
            content = bytes.decodeToString()
        }
    }

    private class FakeSlots : KeySlots {
        val held = mutableMapOf<KeySlot, DeviceKeys>()

        /** The keys can be fetched but not used, as a failing Keystore may behave. */
        var unusable = false
        val broken = mutableSetOf<KeySlot>()

        override fun put(slot: KeySlot, keys: DeviceKeys): Boolean {
            held[slot] = keys
            return true
        }

        override fun adv(slot: KeySlot) = held[slot]?.let { Hmac.of(it.adv) }

        override fun status(slot: KeySlot) =
            held[slot]?.let { if (unusable || slot in broken) Hmac { null } else Hmac.of(it.status) }

        override fun delete(slot: KeySlot) {
            held.remove(slot)
        }
    }

    private val file = FakeFile()
    private val slots = FakeSlots()
    private val first = "7f3c9a524b1e"
    private val second = "000000000001"
    private val scannedAt = "2026-12-30T10:00:00.000Z"

    private fun keys(seed: Int) = DeviceKeys(ByteArray(32) { seed.toByte() }, ByteArray(32) { (seed + 1).toByte() })

    private fun status(id: String, keys: DeviceKeys, code: Int, counter: Int): ByteArray {
        val head = ByteBuffer.allocate(6).put(2).put(code.toByte()).putInt(counter).array()
        val idBytes = ByteArray(6) { id.substring(2 * it, 2 * it + 2).toInt(16).toByte() }
        val tag = Hmac.of(keys.status).sign("proximity/2 status".toByteArray() + idBytes + head)!!
        return head + tag.copyOf(8)
    }

    private val secret = ByteArray(16)

    private fun DeviceStore.write(value: ByteArray, time: String = "10:00:10") =
        receive(false, 0, value, "2026-12-30T${time}Z")

    private fun at(time: String) = Instant.parse("2026-12-30T${time}Z")

    /** A store registered to [first] with the keys of seed 1. */
    private fun registered() = DeviceStore(file, slots).apply {
        scanned(first, secret, scannedAt)
        assertTrue(exchanged(first, keys(1), "123456"))
        assertEquals(GattError.SUCCESS, write(status(first, keys(1), 1, 1)))
    }

    /** The same, with [second] exchanged with the keys of seed 5 and not yet confirmed. */
    private fun waiting() = registered().apply {
        scanned(second, secret, scannedAt)
        assertTrue(exchanged(second, keys(5), "123456"))
    }

    @Test
    fun aSignedActiveMakesThePendingIdCurrent() {
        val store = registered()
        val state = store.state.value
        assertEquals(first, state.deviceId)
        assertEquals(DeviceStatus.ACTIVE, state.shownStatus(null, at("10:00:10")))
        assertEquals(1, state.statusCounter)
        assertNull(state.pending)
        assertEquals(setOf(state.keySlot), slots.held.keys)
    }

    @Test
    fun anUnfinishedAttemptIsNotSaved() {
        val store = registered()
        val saved = file.content
        store.scanned(second, secret, scannedAt)
        assertEquals(saved, file.content)
        assertEquals(DeviceStatus.WAITING, store.state.value.shownStatus(store.attempt.value, at("10:00:10")))
        assertEquals(DeviceStatus.ACTIVE, store.state.value.status)
        assertNull(DeviceStore(file, slots).attempt.value)
    }

    @Test
    fun anAttemptRunsOutAfterThreeMinutes() {
        val store = registered()
        store.scanned(second, secret, scannedAt)
        store.expireAttempt(at("10:02:59.999"))
        assertEquals(second, store.attempt.value?.deviceId)
        store.expireAttempt(at("10:03:00.000"))
        assertNull(store.attempt.value)
        assertFalse(store.exchanged(second, keys(5), "123456"))
        assertEquals(1, slots.held.size)
    }

    @Test
    fun aSavedRegistrationIsNeverDiscardedByTime() {
        val store = waiting()
        store.expireAttempt(at("23:00:00.000"))
        assertEquals(second, DeviceStore(file, slots).state.value.pending?.deviceId)
    }

    @Test
    fun whichIdIsOnAirFollowsFromTheSavedState() {
        val state = waiting().state.value
        assertEquals(second, state.onAir(at("10:02:59.999")))
        assertEquals(first, state.onAir(at("10:03:00.000")))
        assertEquals(second, state.copy(status = DeviceStatus.REPLACED).onAir(at("11:00:00")))
        assertEquals(second, state.copy(deviceId = null).onAir(at("11:00:00")))
        assertEquals(first, state.cancelled().onAir(at("10:00:01")))
        assertNull(DeviceState().onAir(at("10:00:01")))
    }

    /** The desktop said yes late: replaced reaches the old ID, then active reaches the new. */
    @Test
    fun aLateActiveStillArrives() {
        val store = waiting()
        val late = at("10:10:00")
        assertEquals(first, store.state.value.onAir(late))
        assertEquals(DeviceStatus.WAITING, store.state.value.shownStatus(null, late))

        assertEquals(GattError.SUCCESS, store.write(status(first, keys(1), 3, 2), "10:10:00"))
        assertEquals(second, store.state.value.onAir(late))
        assertEquals(DeviceStatus.REPLACED, store.state.value.shownStatus(null, late))
        assertEquals(DeviceStatus.WAITING, store.state.value.shownStatus(null, at("10:02:00")))
        assertNotNull(store.identityKey(second))

        assertEquals(GattError.SUCCESS, store.write(status(second, keys(5), 1, 1), "10:10:00"))
        assertEquals(second, store.state.value.deviceId)
        assertEquals(DeviceStatus.ACTIVE, store.state.value.status)
        assertEquals(setOf(store.state.value.keySlot), slots.held.keys)
    }

    @Test
    fun aSecondScanThatFailsEarlyLeavesThePendingKeys() {
        val store = waiting()
        val before = store.state.value
        store.scanned("000000000002", secret, scannedAt)
        store.expireAttempt(at("10:05:00"))
        assertEquals(before, store.state.value)
        store.write(status(second, keys(5), 1, 1))
        assertEquals(second, store.state.value.deviceId)
    }

    @Test
    fun aLaterExchangeReplacesThePendingOne() {
        val store = waiting()
        store.scanned("000000000002", secret, scannedAt)
        assertTrue(store.exchanged("000000000002", keys(9), "123456"))
        assertEquals("000000000002", store.state.value.pending?.deviceId)
        assertEquals(first, store.state.value.deviceId)
        assertNull(store.identityKey(second))
        assertEquals(2, slots.held.size)
    }

    @Test
    fun aLaterExchangeThatCannotBeSavedKeepsTheEarlierOne() {
        val store = waiting()
        val before = store.state.value
        store.scanned("000000000002", secret, scannedAt)
        file.writeFails = true
        assertFalse(store.exchanged("000000000002", keys(9), "123456"))
        file.writeFails = false
        assertEquals(before, store.state.value)
        assertEquals(2, slots.held.size)
        store.write(status(second, keys(5), 1, 1))
        assertEquals(second, store.state.value.deviceId)
    }

    @Test
    fun aRestartWhilePendingKeepsBothRegistrations() {
        val store = waiting()
        val reloaded = DeviceStore(file, slots)
        assertEquals(store.state.value, reloaded.state.value)
        assertNotNull(reloaded.identityKey(first))
        assertNotNull(reloaded.identityKey(second))
        reloaded.write(status(second, keys(5), 1, 1))
        assertEquals(second, reloaded.state.value.deviceId)
    }

    @Test
    fun aPendingIdIsKeptWhileItsKeysDoNotAnswer() {
        val store = waiting()
        val held = slots.held.toMap()
        slots.held.clear()
        assertEquals(second, DeviceStore(file, slots).state.value.pending?.deviceId)
        slots.held.putAll(held)
        assertNotNull(DeviceStore(file, slots).identityKey(second))
    }

    /** An error makes the desktop send again; success would lose the status for good. */
    @Test
    fun aKeyThatCannotBeFetchedOrUsedAsksForARetry() {
        val store = waiting()
        val before = store.state.value
        // The old ID is on air after 3 minutes, and the new one once the old is replaced.
        val writes = listOf("10:10:00" to status(first, keys(1), 3, 2), "10:00:10" to status(second, keys(5), 1, 1))
        val held = slots.held.toMap()
        slots.held.clear()
        for ((time, value) in writes) assertEquals(GattError.UNLIKELY_ERROR, store.write(value, time))
        slots.held.putAll(held)
        slots.unusable = true
        for ((time, value) in writes) assertEquals(GattError.UNLIKELY_ERROR, store.write(value, time))
        assertEquals(before, store.state.value)

        slots.unusable = false
        for ((time, value) in writes) assertEquals(GattError.SUCCESS, store.write(value, time))
        assertEquals(second, store.state.value.deviceId)
    }

    /** Heard at 2:59 and written at 3:02: the old ID is back on air by then. */
    @Test
    fun anActiveForTheNewIdArrivesWhileTheOldOneIsOnAir() {
        val store = waiting()
        assertEquals(first, store.state.value.onAir(at("10:03:02")))
        assertEquals(GattError.SUCCESS, store.write(status(second, keys(5), 1, 1), "10:03:02"))
        assertEquals(second, store.state.value.deviceId)
        assertEquals(DeviceStatus.ACTIVE, store.state.value.status)
    }

    @Test
    fun aReplacedForTheOldIdArrivesWhileTheNewOneIsOnAir() {
        val store = waiting()
        assertEquals(GattError.SUCCESS, store.write(status(first, keys(1), 3, 2)))
        assertEquals(DeviceStatus.REPLACED, store.state.value.status)
        assertEquals(second, store.state.value.pending?.deviceId)
        assertEquals(2, slots.held.size)
    }

    @Test
    fun oneUnusableKeyMattersOnlyIfTheOtherDoesNotAccept() {
        val store = waiting()
        val pending = store.state.value.pending!!.keySlot
        slots.broken += store.state.value.keySlot
        assertEquals(GattError.UNLIKELY_ERROR, store.write(status(first, keys(1), 3, 2)))
        slots.broken.clear()
        slots.broken += pending
        assertEquals(GattError.SUCCESS, store.write(status(first, keys(1), 3, 2)))
        assertEquals(GattError.UNLIKELY_ERROR, store.write(status(second, keys(5), 1, 1)))
        slots.broken.clear()
        slots.broken += store.state.value.keySlot
        assertEquals(GattError.SUCCESS, store.write(status(second, keys(5), 1, 1)))
        assertEquals(second, store.state.value.deviceId)
    }

    @Test
    fun aStatusSignedForNeitherIdChangesNothingAndIsAcknowledged() {
        val store = waiting()
        val before = store.state.value
        for (value in listOf(
            status(second, keys(1), 1, 9),
            status(first, keys(5), 3, 9),
            status(first, keys(1), 3, 1),
        )) assertEquals(GattError.SUCCESS, store.write(value))
        assertEquals(before, store.state.value)
    }

    @Test
    fun aSignedReplacedForThePendingIdMakesItCurrentAndReplaced() {
        val store = waiting()
        assertEquals(GattError.SUCCESS, store.write(status(second, keys(5), 3, 4)))
        val state = store.state.value
        assertEquals(second, state.deviceId)
        assertEquals(DeviceStatus.REPLACED, state.status)
        assertEquals(4L, state.statusCounter)
        assertNull(state.pending)
        assertEquals(setOf(state.keySlot), slots.held.keys)
        assertNotNull(store.identityKey(second))
    }

    @Test
    fun scanningThePendingIdAgainStartsAnAttemptAndKeepsItsKeys() {
        val store = waiting()
        val before = store.state.value
        store.scanned(second, secret, scannedAt)
        assertEquals(second, store.attempt.value?.deviceId)
        assertEquals(before, store.state.value)
        assertEquals(2, slots.held.size)
        assertTrue(store.exchanged(second, keys(9), "123456"))
        assertEquals(2, slots.held.size)
        store.write(status(second, keys(9), 1, 1))
        assertEquals(second, store.state.value.deviceId)
    }

    @Test
    fun cancelDropsTheAttemptFirstAndThenThePendingOne() {
        val store = waiting()
        store.scanned("000000000002", secret, scannedAt)
        store.cancel()
        assertNull(store.attempt.value)
        assertEquals(second, store.state.value.pending?.deviceId)
        store.cancel()
        assertNull(store.state.value.pending)
        assertEquals(setOf(store.state.value.keySlot), slots.held.keys)
    }

    @Test
    fun anOldCounterAndAForgedTagChangeNothingAndAreAcknowledged() {
        val store = registered()
        val before = store.state.value
        assertEquals(GattError.SUCCESS, store.write(status(first, keys(1), 3, 1)))
        assertEquals(GattError.SUCCESS, store.write(status(first, keys(9), 3, 2)))
        assertEquals(GattError.INVALID_ATTRIBUTE_LENGTH, store.write(ByteArray(2)))
        assertEquals(GattError.INVALID_ATTRIBUTE_LENGTH, DeviceStore(FakeFile(), slots).write(ByteArray(2)))
        assertEquals(before, store.state.value)
    }

    @Test
    fun aStatusThatCannotBeSavedIsAnErrorAndKeepsTheOldKeys() {
        val store = waiting()
        val before = store.state.value
        file.writeFails = true
        assertEquals(GattError.UNLIKELY_ERROR, store.write(status(second, keys(5), 1, 1)))
        assertEquals(before, store.state.value)
        assertEquals(2, slots.held.size)
    }

    @Test
    fun aVersion1FileBecomesReplacedAndDoesNotBroadcast() {
        file.content = """{"instanceId":"a1b2c3d4","deviceId":"$first","status":"active",""" +
            """"broadcastEnabled":true,"registeredAt":"$scannedAt","statusAt":"$scannedAt"}"""
        val store = DeviceStore(file, slots)
        assertEquals(DeviceState(deviceId = first, status = DeviceStatus.REPLACED), store.state.value)
        assertNull(store.identityKey(first))
        assertFalse(file.content!!.contains("instanceId"))
    }

    @Test
    fun aMissingOrCorruptFileStartsAfreshButAReadErrorDoesNot() {
        for (text in listOf(null, "not json", """{"status":"odd","keys":"a"}""")) {
            assertEquals(DeviceState(), DeviceStore(FakeFile(text), FakeSlots()).state.value)
        }
        val busy = FakeFile("saved").apply { readError = IOException("busy") }
        assertThrows(IOException::class.java) { DeviceStore(busy, slots) }
        assertEquals("saved", busy.content)
    }

    @Test
    fun noKeyOrSecretReachesTheFile() {
        registered()
        assertFalse(file.content!!.contains("01".repeat(8)))
    }

    @Test
    fun confirmationIsOverdueAfterTwoMinutesEitherWay() {
        assertFalse(DeviceState.isConfirmationOverdue(scannedAt, at("10:02:00.000")))
        assertTrue(DeviceState.isConfirmationOverdue(scannedAt, at("10:02:00.001")))
        assertFalse(DeviceState.isRecent(scannedAt, at("09:00:00")))
    }
}
