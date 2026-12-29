package dev.proximity.phone.state

import dev.proximity.phone.protocol.MasterStatus
import java.io.FileNotFoundException
import java.io.IOException
import java.time.Instant
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class StateStoreTest {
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

    @Test
    fun theInstanceIdSurvivesANewCode() {
        val store = StateStore(FakeFile())
        val instanceId = store.state.value.instanceId
        store.update { it.registered("7f3c9a524b1e", "t1") }
        store.update { it.withStatus(MasterStatus.REPLACED, "t2") }
        store.update { it.registered("000000000001", "t3") }
        val state = store.state.value
        assertEquals(instanceId, state.instanceId)
        assertEquals("000000000001", state.deviceId)
        assertEquals(Status.WAITING, state.status)
        assertEquals(null, state.statusAt)
    }

    @Test
    fun aNewStoreReadsWhatTheLastOneSaved() {
        val file = FakeFile()
        val first = StateStore(file)
        first.update { it.registered("7f3c9a524b1e", "t1") }
        first.update { it.withStatus(MasterStatus.ACTIVE, "t2") }
        assertEquals(first.state.value, StateStore(file).state.value)
    }

    @Test
    fun aStatusIsIgnoredWithoutAnId() {
        val store = StateStore(FakeFile())
        val before = store.state.value
        store.update { it.withStatus(MasterStatus.ACTIVE, "t1") }
        assertEquals(before, store.state.value)
    }

    @Test
    fun theFrameCarriesTheStoredIds() {
        val unregistered = StoredState(instanceId = "0badf00d")
        assertEquals(null, unregistered.frame())
        assertEquals(
            "e707f56e-117f-3c9a-524b-1e0badf00d00",
            unregistered.registered("7f3c9a524b1e", "t").frame().toString(),
        )
    }

    @Test
    fun confirmationIsOverdueOnlyAfterTwoMinutesOfWaiting() {
        val waiting = StoredState(instanceId = "0badf00d")
            .registered("7f3c9a524b1e", "2026-12-29T17:48:00.000Z")
        val at = { time: String -> Instant.parse("2026-12-29T${time}Z") }
        assertFalse(waiting.isConfirmationOverdue(at("17:50:00.000")))
        assertTrue(waiting.isConfirmationOverdue(at("17:50:00.001")))
        val confirmed = waiting.withStatus(MasterStatus.ACTIVE, "2026-12-29T17:48:04.000Z")
        assertFalse(confirmed.isConfirmationOverdue(at("18:00:00.000")))
    }

    @Test
    fun theSameCodeAgainKeepsTheStatus() {
        val active = StoredState(instanceId = "0badf00d")
            .registered("7f3c9a524b1e", "t1")
            .withStatus(MasterStatus.ACTIVE, "t2")
        assertEquals(active, active.registered("7f3c9a524b1e", "t3"))
        val stopped = active.copy(broadcastEnabled = false)
        assertEquals(active, stopped.registered("7f3c9a524b1e", "t3"))
    }

    @Test
    fun aStatusForTheSessionOfAnOldIdIsNotAccepted() {
        val state = StoredState(instanceId = "0badf00d").registered("000000000001", "t")
        assertTrue(state.acceptsStatusFor("000000000001"))
        assertFalse(state.acceptsStatusFor("7f3c9a524b1e"))
        assertFalse(state.acceptsStatusFor(null))
    }

    @Test
    fun aFailedSaveChangesNothing() {
        val file = FakeFile()
        val store = StateStore(file)
        val before = store.state.value
        file.writeFails = true
        assertFalse(store.update { it.copy(status = Status.ACTIVE) })
        assertEquals(before, store.state.value)
        assertEquals(before, StoredState.fromJson(file.content!!))
    }

    @Test
    fun aReadErrorDoesNotEraseTheRegistration() {
        val file = FakeFile("saved").apply { readError = IOException("busy") }
        assertThrows(IOException::class.java) { StateStore(file) }
        assertEquals("saved", file.content)
    }

    @Test
    fun aCorruptFileStartsAfresh() {
        for (text in listOf(
            "not json",
            """{"instanceId":"a1b2c3d4","status":"odd"}""",
            """{"instanceId":"XYZ","deviceId":null,"status":"unregistered","broadcastEnabled":false}""",
        )) {
            val file = FakeFile(text)
            assertEquals(Status.UNREGISTERED, StateStore(file).state.value.status)
            assertEquals(8, StoredState.fromJson(file.content!!).instanceId.length)
        }
    }
}
