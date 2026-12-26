package io.github.jlai403.lapcraft.app.account

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

class AccountTokenStore internal constructor(
    context: Context,
    private val cipher: TokenCipher,
) {
    constructor(context: Context) : this(context, KeystoreTokenCipher())

    private val prefs = context.getSharedPreferences("account", Context.MODE_PRIVATE)

    fun token(): String? = prefs.getString(KEY, null)?.let { sealed ->
        runCatching { cipher.open(sealed) }.getOrNull()
    }

    fun save(token: String) {
        runCatching { prefs.edit().putString(KEY, cipher.seal(token)).apply() }
    }

    fun accountId(): String? = prefs.getString(ACCOUNT_KEY, null)

    fun saveAccountId(id: String) {
        prefs.edit().putString(ACCOUNT_KEY, id).apply()
    }

    fun clear() {
        prefs.edit().remove(KEY).remove(ACCOUNT_KEY).apply()
    }

    private companion object {
        const val KEY = "session_token"
        const val ACCOUNT_KEY = "account_id"
    }
}

internal interface TokenCipher {
    fun seal(value: String): String
    fun open(sealed: String): String
}

private class KeystoreTokenCipher : TokenCipher {
    override fun seal(value: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key())
        val payload = cipher.iv + cipher.doFinal(value.toByteArray(Charsets.UTF_8))
        return Base64.encodeToString(payload, Base64.NO_WRAP)
    }

    override fun open(sealed: String): String {
        val payload = Base64.decode(sealed, Base64.NO_WRAP)
        val iv = payload.copyOfRange(0, IV_BYTES)
        val body = payload.copyOfRange(IV_BYTES, payload.size)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(128, iv))
        return String(cipher.doFinal(body), Charsets.UTF_8)
    }

    private fun key(): SecretKey {
        val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        (store.getEntry(ALIAS, null) as? KeyStore.SecretKeyEntry)?.let { return it.secretKey }

        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        generator.init(
            KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return generator.generateKey()
    }

    private companion object {
        const val KEYSTORE = "AndroidKeyStore"
        const val ALIAS = "lapcraft-account"
        const val TRANSFORMATION = "AES/GCM/NoPadding"
        const val IV_BYTES = 12
    }
}
