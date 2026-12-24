package app.versoreader.shared.core

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import uniffi.verso_mobile.SecretCipher
import uniffi.verso_mobile.Unsealed

/**
 * Seals the secrets file with an AES-GCM key that never leaves the Android Keystore. The Keystore
 * is slow, and Rust calls this only from its worker threads. The key isn't in any backup, so a
 * file from another phone or an earlier install can't be opened.
 *
 * A key is gone only when the Keystore has none by its name or says it is permanently
 * invalidated. Every other error may pass, also an UnrecoverableKeyException, which is what a
 * Keystore that didn't answer gives.
 */
class KeystoreCipher(private val alias: String = "verso-secrets") : SecretCipher {
    override fun encrypt(plain: ByteArray, mayReplaceKey: Boolean): ByteArray? {
        val sealed = attempt("encrypting") {
            try {
                seal(key() ?: newKey(), plain)
            } catch (_: KeyPermanentlyInvalidatedException) {
                seal(newKey(), plain)
            }
        }
        if (sealed != null || !mayReplaceKey) return sealed
        return attempt("replacing the key") { seal(newKey(), plain) }
    }

    override fun decrypt(sealed: ByteArray): Unsealed = attempt("decrypting") {
        val key = key()
        if (key == null || sealed.size <= IV_BYTES) {
            lost(if (key == null) "the key is gone" else "the file is too short")
        } else {
            try {
                val cipher = Cipher.getInstance(TRANSFORMATION)
                cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(TAG_BITS, sealed, 0, IV_BYTES))
                Unsealed.Opened(cipher.doFinal(sealed, IV_BYTES, sealed.size - IV_BYTES))
            } catch (_: KeyPermanentlyInvalidatedException) {
                lost("the key was invalidated")
            } catch (_: AEADBadTagException) {
                lost("the file is damaged or another key's")
            }
        }
    } ?: Unsealed.FailedForNow

    private fun lost(why: String): Unsealed {
        VersoLog.w("KeystoreCipher", why)
        return Unsealed.Lost
    }

    /** The Keystore picks a fresh IV each time; it goes in front of the sealed bytes. */
    private fun seal(key: SecretKey, plain: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key)
        val iv = cipher.iv
        check(iv.size == IV_BYTES) { "unexpected IV size" }
        return iv + cipher.doFinal(plain)
    }

    /**
     * Null when there is none. Before Android 12 a Keystore that didn't answer reads as none too,
     * so that is asked twice.
     */
    private fun key(): SecretKey? = findKey() ?: run {
        Thread.sleep(RETRY_MS)
        findKey()
    }

    private fun findKey(): SecretKey? =
        KeyStore.getInstance(KEYSTORE).apply { load(null) }.getKey(alias, null) as SecretKey?

    private fun newKey(): SecretKey {
        val spec = KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(KEY_BITS)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE).apply { init(spec) }.generateKey()
    }

    /**
     * [block]'s value, or null when it failed twice. Vendor Keystores throw all sorts, and an
     * exception must not cross into Rust.
     */
    private fun <T : Any> attempt(what: String, block: () -> T): T? {
        repeat(2) { failures ->
            try {
                if (failures > 0) Thread.sleep(RETRY_MS)
                return block()
            } catch (e: Exception) {
                VersoLog.w("KeystoreCipher", "$what failed: ${e.javaClass.simpleName}")
            }
        }
        return null
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val KEY_BITS = 256
        const val IV_BYTES = 12
        const val TAG_BITS = 128
        const val RETRY_MS = 100L
    }
}
