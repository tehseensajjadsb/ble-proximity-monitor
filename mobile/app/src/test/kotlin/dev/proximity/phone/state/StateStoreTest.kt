package dev.proximity.phone.state

import dev.proximity.phone.protocol.MasterStatus
import java.io.FileNotFoundException
import java.io.IOException
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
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
