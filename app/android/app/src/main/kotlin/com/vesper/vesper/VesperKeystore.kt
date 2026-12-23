package com.vesper.vesper

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

object VesperKeystore {
    private const val LEGACY_ALIAS = "vesper-secrets-v1"
    private const val ALIAS = "vesper-secrets-v2"
    private const val KEYSTORE = "AndroidKeyStore"
    private const val TRANSFORMATION = "AES/GCM/NoPadding"
    private const val VERSION_LEGACY: Byte = 1
    private const val VERSION: Byte = 2

    @Volatile private var cachedKey: SecretKey? = null
    @Volatile private var cachedLegacyKey: SecretKey? = null

    init {
        System.loadLibrary("vpn_core")
    }

    @JvmStatic
    private external fun nativeConfigure()

    fun configure() {
        nativeConfigure()
    }

    @JvmStatic
    fun seal(plaintext: ByteArray): ByteArray {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, secretKey())
        val iv = cipher.iv
        val ciphertext = cipher.doFinal(plaintext)
        val output = ByteArray(1 + iv.size + ciphertext.size)
        output[0] = VERSION
        iv.copyInto(output, 1)
        ciphertext.copyInto(output, 1 + iv.size)
        return output
    }

    @JvmStatic
    fun unseal(payload: ByteArray): ByteArray {
        if (payload.size <= 13) {
            throw IllegalArgumentException("Unsupported Vesper Keystore payload")
        }
        val version = payload[0]
        val key = when (version) {
            VERSION -> secretKey()
            VERSION_LEGACY -> legacyKey()
            else -> throw IllegalArgumentException("Unsupported Vesper Keystore payload")
        }
        val iv = payload.copyOfRange(1, 13)
        val ciphertext = payload.copyOfRange(13, payload.size)
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, key, javax.crypto.spec.GCMParameterSpec(128, iv))
        return cipher.doFinal(ciphertext)
    }

    private fun secretKey(): SecretKey {
        cachedKey?.let { return it }
        synchronized(this) {
            cachedKey?.let { return it }
            val key = loadOrCreate(ALIAS)
            cachedKey = key
            return key
        }
    }

    private fun legacyKey(): SecretKey {
        cachedLegacyKey?.let { return it }
        synchronized(this) {
            cachedLegacyKey?.let { return it }
            val key = loadOrCreate(LEGACY_ALIAS)
            cachedLegacyKey = key
            return key
        }
    }

    private fun loadOrCreate(alias: String): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE).apply { load(null) }
        val existing = keyStore.getKey(alias, null)
        if (existing is SecretKey) {
            return existing
        }
        return generateKey(alias)
    }

    private fun generateKey(alias: String): SecretKey {
        val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
        val spec = KeyGenParameterSpec.Builder(
            alias,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .setRandomizedEncryptionRequired(true)
            .setUserAuthenticationRequired(false)
        generator.init(spec.build())
        return generator.generateKey()
    }
}
