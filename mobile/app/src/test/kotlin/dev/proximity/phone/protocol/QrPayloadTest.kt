package dev.proximity.phone.protocol

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class QrPayloadTest {
    @Test
    fun acceptsTheExampleAndExtraFields() {
        for (text in listOf(
            """{ "v": 1, "id": "7f3c9a524b1e" }""",
            """{"id":"7f3c9a524b1e","v":1,"name":"x","more":{"a":[1]}}""",
        )) {
            assertEquals(text, "7f3c9a524b1e", QrPayload.parseDeviceId(text))
        }
    }

    @Test
    fun rejectsEverythingElse() {
        for (text in listOf(
            """{"v":2,"id":"7f3c9a524b1e"}""",
            """{"v":"1","id":"7f3c9a524b1e"}""",
            """{"id":"7f3c9a524b1e"}""",
            """{"v":1}""",
            """{"v":1,"id":"7F3C9A524B1E"}""",
            """{"v":1,"id":"7f3c9a524b1"}""",
            """{"v":1,"id":"7f3c9a524b1e0"}""",
            """{"v":1,"id":null}""",
            """{"v":1,"id":123456789012}""",
            """{v:1,id:"7f3c9a524b1e"}""",
            """[1,"7f3c9a524b1e"]""",
            """{"v":1,"id":"7f3c9a524b1e"} trailing""",
            "not JSON",
            "",
        )) {
            assertNull(text, QrPayload.parseDeviceId(text))
        }
    }
}
