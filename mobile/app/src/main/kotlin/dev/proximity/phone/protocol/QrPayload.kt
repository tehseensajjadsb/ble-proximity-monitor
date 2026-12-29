package dev.proximity.phone.protocol

import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** The QR code of section 4.4. */
object QrPayload {
    /** The device ID, or null if the text is not a valid version 1 code. Other fields are ignored. */
    fun parseDeviceId(text: String): String? {
        val json = try {
            Json.parseToJsonElement(text) as? JsonObject
        } catch (_: SerializationException) {
            null
        } ?: return null
        val version = json["v"] as? JsonPrimitive ?: return null
        if (version.isString || version.content != "1") return null
        val id = json["id"] as? JsonPrimitive ?: return null
        return id.content.takeIf { id.isString && IdentityFrame.isDeviceId(it) }
    }
}
