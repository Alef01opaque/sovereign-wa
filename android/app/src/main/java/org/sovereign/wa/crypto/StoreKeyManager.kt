package org.sovereign.wa.crypto

import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.io.File
import java.security.KeyStore
import java.security.SecureRandom
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Manages the local SQLCipher database key.
 *
 * The 32-byte key is generated once, wrapped with an Android Keystore AES-GCM key
 * (StrongBox where available, TEE otherwise) and stored as an IV+ciphertext blob
 * in app-private storage. The plaintext key exists only in memory for the life of
 * the process; it is never written to disk. If the blob cannot be unwrapped we
 * return null and the caller fails closed (re-pair), never regenerating the key.
 */
object StoreKeyManager {
    private const val KEYSTORE = "AndroidKeyStore"
    private const val WRAP_ALIAS = "sovereign_wa_store_wrap_key"
    private const val WRAPPED_FILE = "store_key.wrapped"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
    private const val IV_LEN = 12

    private fun wrapKey(context: Context): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (keyStore.getEntry(WRAP_ALIAS, null) as? KeyStore.SecretKeyEntry)?.let {
            return it.secretKey
        }

        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        val builder = KeyGenParameterSpec.Builder(
            WRAP_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)

        val hasStrongBox = Build.VERSION.SDK_INT >= Build.VERSION_CODES.P &&
            context.packageManager.hasSystemFeature(PackageManager.FEATURE_STRONGBOX_KEYSTORE)
        if (hasStrongBox) {
            try {
                builder.setIsStrongBoxBacked(true)
            } catch (_: Exception) {
                // Fall back to TEE for key creation only; the alias is stable.
            }
        }

        generator.init(builder.build())
        return generator.generateKey()
    }

    fun ensureKey(context: Context): String? {
        return try {
            val key = wrapKey(context)
            val wrappedFile = File(context.filesDir, WRAPPED_FILE)

            if (wrappedFile.exists()) {
                val blob = Base64.decode(wrappedFile.readText(), Base64.NO_WRAP)
                if (blob.size <= IV_LEN) return null
                val iv = blob.copyOfRange(0, IV_LEN)
                val cipher = Cipher.getInstance(TRANSFORMATION)
                cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, iv))
                val plain = cipher.doFinal(blob.copyOfRange(IV_LEN, blob.size))
                return plain.toHex()
            }

            val raw = ByteArray(32).also { SecureRandom().nextBytes(it) }
            val hex = raw.toHex()
            val cipher = Cipher.getInstance(TRANSFORMATION)
            cipher.init(Cipher.ENCRYPT_MODE, key)
            val iv = cipher.iv
            val ciphertext = cipher.doFinal(raw)
            raw.fill(0)

            val blob = iv + ciphertext
            val tmp = File(context.filesDir, "$WRAPPED_FILE.tmp")
            tmp.writeText(Base64.encodeToString(blob, Base64.NO_WRAP))
            if (!tmp.renameTo(wrappedFile)) {
                tmp.delete()
                return null
            }
            hex
        } catch (_: Exception) {
            // Fail closed: invalid key, StrongBox unavailable, or corrupted blob.
            null
        }
    }

    private fun ByteArray.toHex(): String = buildString(this.size * 2) {
        for (b in this@toHex) {
            append("%02x".format(b.toInt() and 0xff))
        }
    }
}