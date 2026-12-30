package dev.proximity.phone.protocol

import java.math.BigInteger
import java.security.AlgorithmParameters
import java.security.KeyFactory
import java.security.KeyPair
import java.security.KeyPairGenerator
import java.security.PrivateKey
import java.security.interfaces.ECPublicKey
import java.security.spec.ECFieldFp
import java.security.spec.ECGenParameterSpec
import java.security.spec.ECParameterSpec
import java.security.spec.ECPoint
import java.security.spec.ECPublicKeySpec
import javax.crypto.KeyAgreement

/** P-256 with the platform's own implementation. Public keys travel as X then Y, 64 bytes. */
object P256 {
    private const val COORDINATE = 32
    const val PUBLIC_KEY_LENGTH = 2 * COORDINATE

    internal val parameters: ECParameterSpec by lazy {
        AlgorithmParameters.getInstance("EC")
            .apply { init(ECGenParameterSpec("secp256r1")) }
            .getParameterSpec(ECParameterSpec::class.java)
    }

    fun newKeyPair(): KeyPair = KeyPairGenerator.getInstance("EC")
        .apply { initialize(ECGenParameterSpec("secp256r1")) }
        .generateKeyPair()

    fun encode(key: ECPublicKey): ByteArray = coordinate(key.w.affineX) + coordinate(key.w.affineY)

    /** The key, or null unless these are 64 bytes naming a point on the curve. */
    fun decode(bytes: ByteArray): ECPublicKey? {
        if (bytes.size != PUBLIC_KEY_LENGTH) return null
        val x = BigInteger(1, bytes.copyOfRange(0, COORDINATE))
        val y = BigInteger(1, bytes.copyOfRange(COORDINATE, PUBLIC_KEY_LENGTH))
        if (!isOnCurve(x, y)) return null
        val spec = ECPublicKeySpec(ECPoint(x, y), parameters)
        return KeyFactory.getInstance("EC").generatePublic(spec) as ECPublicKey
    }

    // Checked here rather than left to the provider, because not every provider checks.
    private fun isOnCurve(x: BigInteger, y: BigInteger): Boolean {
        val curve = parameters.curve
        val p = (curve.field as ECFieldFp).p
        if (x >= p || y >= p) return false
        val right = x.modPow(BigInteger.valueOf(3), p) + curve.a * x + curve.b
        return y.modPow(BigInteger.valueOf(2), p) == right.mod(p)
    }

    /** The X coordinate of the ECDH result, 32 bytes. */
    fun sharedSecret(mine: PrivateKey, theirs: ECPublicKey): ByteArray =
        KeyAgreement.getInstance("ECDH").run {
            init(mine)
            doPhase(theirs, true)
            generateSecret()
        }

    private fun coordinate(value: BigInteger): ByteArray {
        val bytes = value.toByteArray()
        // BigInteger adds a sign byte to large values and drops leading zeros from small ones.
        return ByteArray(COORDINATE).also {
            val length = minOf(bytes.size, COORDINATE)
            bytes.copyInto(it, COORDINATE - length, bytes.size - length)
        }
    }
}
