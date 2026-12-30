package dev.proximity.phone.protocol

import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

/** The QR code of section 4.4. */
object QrPayload {
    /** What a version 2 code holds. [secret] is used once and never stored or logged. */
    class Registration(val deviceId: String, val secret: ByteArray)

    private val SECRET = Regex("[0-9a-f]{32}")

    /** A version 2 code, or null if the text is not one. Other fields are ignored. */
    fun parse(text: String): Registration? {
        val json = try {
            Json.parseToJsonElement(text) as? JsonObject
        } catch (_: SerializationException) {
            null
        } ?: return null
        val version = json["v"] as? JsonPrimitive ?: return null
        if (version.isString || version.content != "2") return null
        val id = json["id"] as? JsonPrimitive ?: return null
        val secret = json["s"] as? JsonPrimitive ?: return null
        if (!id.isString || !IdentityFrame.isDeviceId(id.content)) return null
        if (!secret.isString || !SECRET.matches(secret.content)) return null
        return Registration(id.content, hexBytes(secret.content))
    }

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
