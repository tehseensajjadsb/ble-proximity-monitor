package dev.proximity.phone.protocol

import java.math.BigInteger
import java.security.KeyFactory
import java.security.KeyPair
import java.security.spec.ECPrivateKeySpec
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** Every value of section 4.8, and rejection when one bit of a tag or code is changed. */
class Version2Test {
    private val id = "7f3c9a524b1e"
    private val secret = hexBytes("000102030405060708090a0b0c0d0e0f")
    private val r = hexBytes("101112131415161718191a1b1c1d1e1f")
    private val phonePriv = "06c805fb5175e8f9625a037b6667056f01713403c17c4a48147ab6d0bb3d52a8"
    private val phonePub = hexBytes(
        "9685ee9bc7268d0bac1ce3551bbaf1bdac035cb1539a4add368051fec595d504" +
            "0bd67bd1085b843ab42289515cdd43b60104b0b9785e8f169881064f7e443a1e",
    )
    private val masterPriv = "9c2dfb8198496c7ef16e55ef6ec7926ae23563d94303f38da4df261b15b5b24c"
    private val masterPub = hexBytes(
        "564c1894909735f6fe4972b99e484706fb9500b71d87aa4578221c62d1583cbc" +
            "7939ff64719add8c534a30758e4ce80d6a15843e3509f1585dfd9d276ec28053",
    )
    private val commit = "6feb1121079d701596b8afb618948a1b8407ad4afddc6fb8720d9f78908abdb7"
    private val masterTag = hexBytes("b708a58bd18f2af25df2c7937633dd05")
    private val z = "b3c7edcafc740a8dd3dc95a57123da54488c71e72a078956d6af17fecd567df3"
    private val kAdv = "65815eb48a2ac98edd76d662c0e600deb17580f957de878f069c83253f2e53a3"
    private val kStatus = "d5a9b0cf2975addbb8d3b2454a552c29d249ded3c068cdf8a8c9212347aa5019"
    private val phoneTag = "c83acd3b997145372b6932e16bf7e38c"
    private val active = hexBytes("0201000000010874c2d83a204309")
    private val replaced = hexBytes("0203000000022692e21d53dde01a")

    private fun privateKey(hex: String) = KeyFactory.getInstance("EC")
        .generatePrivate(ECPrivateKeySpec(BigInteger(hex, 16), P256.parameters))

    private fun pairing() = Pairing(id, secret, KeyPair(P256.decode(phonePub), privateKey(phonePriv)), r)

    private fun ByteArray.flipped(bit: Int) =
        copyOf().also { it[bit / 8] = (it[bit / 8].toInt() xor (1 shl (bit % 8))).toByte() }

    @Test
    fun commitAndPairingFrame() {
        val commitment = pairing().commit
        assertEquals(commit, commitment.toHex())
        assertEquals("e707f56e-227f-3c9a-524b-1e6feb112107", Frames.pairing(id, commitment).toString())
    }

    @Test
    fun bothSidesReachTheSameSharedSecret() {
        assertEquals(z, P256.sharedSecret(privateKey(phonePriv), P256.decode(masterPub)!!).toHex())
        assertEquals(z, P256.sharedSecret(privateKey(masterPriv), P256.decode(phonePub)!!).toHex())
    }

    @Test
    fun keyExchange() {
        val result = pairing().accept(masterPub + masterTag)!!
        assertEquals(kAdv, result.keys.adv.toHex())
        assertEquals(kStatus, result.keys.status.toHex())
        assertEquals((phonePub + r).toHex() + phoneTag, result.value.toHex())
        assertEquals("687052", result.checkNumber)
    }

    @Test
    fun rejectsTheDesktopsWriteWithAnyBitChanged() {
        val write = masterPub + masterTag
        for (bit in 0 until write.size * 8) assertNull("bit $bit", pairing().accept(write.flipped(bit)))
        assertNull(pairing().accept(write.copyOf(79)))
        assertNull(pairing().accept(write + 0))
    }

    /** A tag made with S does not make a key that is off the curve acceptable. */
    @Test
    fun rejectsAKeyOffTheCurveEvenWithAValidTag() {
        val pairing = pairing()
        val offCurve = masterPub.flipped(511)
        val tag = Hmac.of(secret)
            .sign(ascii("proximity/2 master") + hexBytes(id) + pairing.commit + offCurve)!!
            .copyOf(16)
        assertNull(pairing.accept(offCurve + tag))
    }

    @Test
    fun publicKeys() {
        assertArrayEquals(phonePub, P256.encode(P256.decode(phonePub)!!))
        assertNull(P256.decode(ByteArray(64)))
        assertNull(P256.decode(ByteArray(64) { -1 }))
        assertNull(P256.decode(phonePub.copyOf(63)))
        val fresh = P256.newKeyPair().public as java.security.interfaces.ECPublicKey
        assertNotNull(P256.decode(P256.encode(fresh)))
    }

    /** BigInteger drops leading zeros, which the 64 bytes must keep. X is zero in this point. */
    @Test
    fun keepsLeadingZerosInACoordinate() {
        val point = ByteArray(32) + hexBytes("66485c780e2f83d72433bd5d84a06bb6541c2af31dae871728bf856a174f93f4")
        assertArrayEquals(point, P256.encode(P256.decode(point)!!))
    }

    @Test
    fun takesNoSecondWriteAfterAValidOne() {
        val pairing = pairing()
        assertNotNull(pairing.accept(masterPub + masterTag))
        assertNull(pairing.accept(masterPub + masterTag))
    }

    @Test
    fun takesNoSecondWriteAfterAnInvalidOne() {
        for (bad in listOf((masterPub + masterTag).flipped(0), ByteArray(1))) {
            val pairing = pairing()
            assertNull(pairing.accept(bad))
            assertNull(pairing.accept(masterPub + masterTag))
        }
    }

    @Test
    fun identityFrames() {
        val adv = Hmac.of(hexBytes(kAdv))
        assertEquals("e707f56e-217f-3c9a-524b-1e182003feb6", Frames.identity(id, adv, 2_000_000).toString())
        assertEquals("e707f56e-217f-3c9a-524b-1ea1f5e113a9", Frames.identity(id, adv, 2_000_001).toString())
    }

    @Test
    fun slotsChangeEveryFifteenMinutes() {
        assertEquals(2_000_000, Frames.slot(1_800_000_000))
        assertEquals(2_000_000, Frames.slot(1_800_000_899))
        assertEquals(2_000_001, Frames.slot(1_800_000_900))
    }

    private fun evaluate(value: ByteArray, last: Long = 0, prepared: Boolean = false, offset: Int = 0) =
        SignedStatus.evaluate(prepared, offset, value, id, Hmac.of(hexBytes(kStatus)), last)

    @Test
    fun signedStatuses() {
        assertEquals(SignedStatus.Accepted(SignedMasterStatus.ACTIVE, 1), evaluate(active))
        assertEquals(SignedStatus.Accepted(SignedMasterStatus.REPLACED, 2), evaluate(replaced, last = 1))
    }

    @Test
    fun ignoresAStatusWithAnyBitChanged() {
        for (value in listOf(active, replaced)) {
            for (bit in 0 until value.size * 8) {
                assertEquals("bit $bit", SignedStatus.Ignored, evaluate(value.flipped(bit)))
            }
        }
    }

    @Test
    fun ignoresAnOldOrRepeatedCounter() {
        assertEquals(SignedStatus.Ignored, evaluate(active, last = 1))
        assertEquals(SignedStatus.Ignored, evaluate(replaced, last = 3))
    }

    @Test
    fun rejectsTheWrongShapeOfWrite() {
        assertEquals(SignedStatus.Rejected(0x0D), evaluate(active.copyOf(13)))
        assertEquals(SignedStatus.Rejected(0x0D), evaluate(active + 0))
        assertEquals(SignedStatus.Rejected(0x07), evaluate(active, offset = 1))
        assertEquals(SignedStatus.Rejected(0x06), evaluate(active, prepared = true))
    }

    /** A key the provider will not sign with, as a Keystore key can turn out to be. */
    @Test
    fun aKeyThatCannotSignIsAResultAndNotACrash() {
        val broken = Hmac.of(object : javax.crypto.SecretKey {
            override fun getAlgorithm() = "HmacSHA256"
            override fun getFormat(): String? = null
            override fun getEncoded(): ByteArray? = null
        })
        assertNull(broken.sign(ByteArray(1)))
        assertNull(Frames.identity(id, broken, 2_000_000))
        assertEquals(SignedStatus.Unverifiable, SignedStatus.evaluate(false, 0, active, id, broken, 0))
    }

    @Test
    fun parsesTheVersion2Code() {
        val code = QrPayload.parse("""{"v":2,"id":"$id","s":"000102030405060708090a0b0c0d0e0f","x":1}""")!!
        assertEquals(id, code.deviceId)
        assertArrayEquals(secret, code.secret)
    }

    @Test
    fun rejectsOtherCodes() {
        val s = "000102030405060708090a0b0c0d0e0f"
        for (text in listOf(
            """{"v":1,"id":"$id","s":"$s"}""",
            """{"v":"2","id":"$id","s":"$s"}""",
            """{"v":2,"id":"${id.uppercase()}","s":"$s"}""",
            """{"v":2,"id":"${id.drop(1)}","s":"$s"}""",
            """{"v":2,"id":"$id","s":"${s.uppercase()}"}""",
            """{"v":2,"id":"$id","s":"${s.drop(2)}"}""",
            """{"v":2,"id":"$id"}""",
            "not JSON",
        )) assertNull(text, QrPayload.parse(text))
    }
}
