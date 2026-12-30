package dev.proximity.phone.protocol

import java.math.BigInteger
import java.security.KeyPair
import java.security.interfaces.ECPublicKey

/** The keys a registration produces. Held in memory only until they are put in the Keystore. */
class DeviceKeys(val adv: ByteArray, val status: ByteArray)

/** What the phone derives from a valid write by the desktop. */
class PairingResult(
    val keys: DeviceKeys,
    /** The 96 bytes the desktop reads next: PhonePub, r and the phone's tag. */
    val value: ByteArray,
    /** Six digits, for the operator to compare with the laptop. */
    val checkNumber: String,
)

/**
 * The phone's side of section 4.5, for one attempt, and good for one write only. Every attempt
 * needs a new key pair and new random bytes.
 *
 * Someone who knows S learns PhonePub and r from the answer to one write. If a second write were
 * taken, they could first search for a key that gives the check number they want.
 */
class Pairing(
    deviceId: String,
    private val secret: ByteArray,
    private val keyPair: KeyPair,
    private val random: ByteArray,
) {
    private val id = Frames.idBytes(deviceId)
    private val publicKey = P256.encode(keyPair.public as ECPublicKey)

    private var used = false

    init {
        require(secret.size == SECRET_LENGTH) { "S must be 16 bytes" }
        require(random.size == RANDOM_LENGTH) { "r must be 16 bytes" }
    }

    /** C, which the desktop reads before it shows its own key. */
    val commit: ByteArray = sha256(publicKey + random)
        get() = field.copyOf()

    /**
     * Takes the desktop's write of MasterPub and its tag. Returns null, and reveals nothing, if
     * the length or tag is wrong or the key is not on the curve, and on every call after the
     * first, whatever became of that one.
     */
    @Synchronized
    fun accept(write: ByteArray): PairingResult? {
        if (used) return null
        used = true
        if (write.size != MASTER_WRITE_LENGTH) return null
        val masterBytes = write.copyOfRange(0, P256.PUBLIC_KEY_LENGTH)
        val tag = write.copyOfRange(P256.PUBLIC_KEY_LENGTH, MASTER_WRITE_LENGTH)
        val commit = commit
        val expected = Hmac.of(secret).sign(ascii("proximity/2 master") + id + commit + masterBytes)
        if (!sameBytes(tag, expected.copyOf(TAG_LENGTH))) return null
        val master = P256.decode(masterBytes) ?: return null

        val transcript = id + commit + masterBytes + publicKey + random
        val keys = hkdf(
            salt = secret,
            input = P256.sharedSecret(keyPair.private, master),
            info = ascii("proximity/2 keys") + transcript,
            length = 64,
        )
        val status = keys.copyOfRange(32, 64)
        val sign = Hmac.of(status)
        val phoneTag = sign.sign(ascii("proximity/2 phone") + transcript).copyOf(TAG_LENGTH)
        val check = BigInteger(1, sign.sign(ascii("proximity/2 check") + transcript).copyOf(8))
            .mod(BigInteger.valueOf(1_000_000))
        return PairingResult(
            keys = DeviceKeys(adv = keys.copyOfRange(0, 32), status = status),
            value = publicKey + random + phoneTag,
            checkNumber = check.toString().padStart(6, '0'),
        )
    }

    companion object {
        const val SECRET_LENGTH = 16
        const val RANDOM_LENGTH = 16
        private const val TAG_LENGTH = 16
        const val MASTER_WRITE_LENGTH = P256.PUBLIC_KEY_LENGTH + TAG_LENGTH
    }
}
