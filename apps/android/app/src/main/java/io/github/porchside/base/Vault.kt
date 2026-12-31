package io.github.porchside.base

import android.content.SharedPreferences
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.core.content.edit
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/** Keeps the sign-in with a key that never leaves this device. */
class Vault(private val settings: SharedPreferences) {
    fun read(): String? {
        val kept = settings.getString(NAME, null)?.let { Base64.decode(it, Base64.NO_WRAP) } ?: return null
        return try {
            val cipher = Cipher.getInstance(KIND)
            cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, kept, 0, SALT))
            String(cipher.doFinal(kept, SALT, kept.size - SALT))
        } catch (_: GeneralSecurityException) {
            // Such as after moving to a new phone. Then someone signs in again.
            null
        } catch (_: IllegalArgumentException) {
            null
        }
    }

    fun write(session: String?) {
        if (session == null) return settings.edit { remove(NAME) }
        val cipher = Cipher.getInstance(KIND)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val kept = cipher.iv + cipher.doFinal(session.toByteArray())
        settings.edit { putString(NAME, Base64.encodeToString(kept, Base64.NO_WRAP)) }
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(STORE).apply { load(null) }
        (store.getKey(NAME, null) as? SecretKey)?.let { return it }
        val purposes = KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        val wanted = KeyGenParameterSpec.Builder(NAME, purposes)
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, STORE).apply { init(wanted) }.generateKey()
    }

    private companion object {
        const val NAME = "session"
        const val STORE = "AndroidKeyStore"
        const val KIND = "AES/GCM/NoPadding"
        const val SALT = 12
    }
}
