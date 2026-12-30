package dev.proximity.phone.state

import android.security.keystore.KeyProperties
import android.security.keystore.KeyProtection
import dev.proximity.phone.protocol.DeviceKeys
import dev.proximity.phone.protocol.Hmac
import java.io.IOException
import java.security.GeneralSecurityException
import java.security.KeyStore
import java.security.ProviderException
import javax.crypto.SecretKey
import javax.crypto.spec.SecretKeySpec

/** The keys of the current ID and of a pending one. Their bytes go in and never come out. */
interface KeySlots {
    /** False if the keys could not be stored. */
    fun put(slot: KeySlot, keys: DeviceKeys): Boolean

    /** Null if the slot is empty or cannot be used. */
    fun adv(slot: KeySlot): Hmac?

    fun status(slot: KeySlot): Hmac?

    fun delete(slot: KeySlot)
}

/**
 * Non-exportable HMAC keys in Android Keystore. They ask for no unlock and no user
 * authentication, because codes are made and statuses checked while the phone is locked.
 */
class AndroidKeySlots : KeySlots {
    private val store: KeyStore by lazy { KeyStore.getInstance(PROVIDER).apply { load(null) } }

    override fun put(slot: KeySlot, keys: DeviceKeys): Boolean = guard(false) {
        import(alias(slot, ADV), keys.adv)
        import(alias(slot, STATUS), keys.status)
        true
    }

    override fun adv(slot: KeySlot): Hmac? = key(alias(slot, ADV))

    override fun status(slot: KeySlot): Hmac? = key(alias(slot, STATUS))

    override fun delete(slot: KeySlot) {
        for (use in listOf(ADV, STATUS)) guard(Unit) { store.deleteEntry(alias(slot, use)) }
    }

    private fun import(alias: String, bytes: ByteArray) = store.setEntry(
        alias,
        KeyStore.SecretKeyEntry(SecretKeySpec(bytes, "HmacSHA256")),
        KeyProtection.Builder(KeyProperties.PURPOSE_SIGN).build(),
    )

    private fun key(alias: String): Hmac? = guard(null) { (store.getKey(alias, null) as SecretKey?)?.let(Hmac::of) }

    // The Keystore reports its own failures in all three ways.
    private fun <T> guard(otherwise: T, action: () -> T): T = try {
        action()
    } catch (_: GeneralSecurityException) {
        otherwise
    } catch (_: ProviderException) {
        otherwise
    } catch (_: IOException) {
        otherwise
    }

    private fun alias(slot: KeySlot, use: String) = "keys-${slot.key}-$use"

    private companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ADV = "adv"
        const val STATUS = "status"
    }
}
