package dev.proximity.phone.protocol

import java.security.GeneralSecurityException
import java.security.MessageDigest
import java.security.ProviderException
import javax.crypto.Mac
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

/**
 * HMAC-SHA256 under one key. An interface, because after registration the keys live in Android
 * Keystore and their bytes can no longer be read.
 */
fun interface Hmac {
    /** The tag, or null if the key cannot be used just now, which a Keystore key may not. */
    fun sign(data: ByteArray): ByteArray?

    companion object {
        /** For keys held in memory: the QR code's secret, and the keys during an exchange. */
        fun of(key: ByteArray): Hmac = of(SecretKeySpec(key, "HmacSHA256"))

        /** For a key that may not give out its bytes, as in Android Keystore. */
        fun of(key: SecretKey): Hmac = Hmac { data ->
            try {
                hmac(key, data)
            } catch (_: GeneralSecurityException) {
                null
            } catch (_: ProviderException) {
                null
            }
        }
    }
}

/** For keys whose bytes are in memory, where a failure to sign is not expected. */
internal fun hmac(key: ByteArray, data: ByteArray): ByteArray = hmac(SecretKeySpec(key, "HmacSHA256"), data)

private fun hmac(key: SecretKey, data: ByteArray): ByteArray =
    Mac.getInstance("HmacSHA256").apply { init(key) }.doFinal(data)

internal fun sha256(data: ByteArray): ByteArray = MessageDigest.getInstance("SHA-256").digest(data)

/** Compares a received tag with the expected one without stopping at the first difference. */
internal fun sameBytes(a: ByteArray, b: ByteArray): Boolean = MessageDigest.isEqual(a, b)

/** RFC 5869 with SHA-256. */
internal fun hkdf(salt: ByteArray, input: ByteArray, info: ByteArray, length: Int): ByteArray {
    require(length in 1..255 * 32) { "HKDF cannot make that many bytes" }
    val extracted = hmac(salt, input)
    var block = ByteArray(0)
    var output = ByteArray(0)
    var counter = 1
    while (output.size < length) {
        block = hmac(extracted, block + info + counter.toByte())
        output += block
        counter++
    }
    return output.copyOf(length)
}

internal fun ascii(text: String): ByteArray = text.toByteArray(Charsets.US_ASCII)

internal fun ByteArray.toHex(): String = joinToString("") { "%02x".format(it) }

internal fun hexBytes(text: String): ByteArray {
    require(text.length % 2 == 0 && text.all { it in '0'..'9' || it in 'a'..'f' }) { "not lowercase hex" }
    return ByteArray(text.length / 2) { text.substring(2 * it, 2 * it + 2).toInt(16).toByte() }
}
