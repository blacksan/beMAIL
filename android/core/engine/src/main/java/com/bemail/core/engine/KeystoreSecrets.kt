package com.bemail.core.engine

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import com.bemail.core.engine.ffi.PlatformSecrets
import com.bemail.core.engine.ffi.SecretException
import java.io.File
import java.io.FileOutputStream
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

private const val ALIAS = "bemail.passwords"
private const val VERSION: Byte = 1
private const val IV_BYTES = 12
private const val TAG_BITS = 128

/** An AES key that lives in the Android Keystore and cannot be read out of it. */
internal fun keystoreKey(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
    val spec = KeyGenParameterSpec.Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .setKeySize(256)
        .build()
    return KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore").apply { init(spec) }.generateKey()
}

/**
 * Passwords, each in its own file in [dir], encrypted with AES-GCM. [dir] must be private to the app and outside
 * backups. Error text never includes a password.
 */
class KeystoreSecrets(private val dir: File, private val key: () -> SecretKey = ::keystoreKey) : PlatformSecrets {
    private fun file(name: String) = File(dir, MessageDigest.getInstance("SHA-256").digest(name.toByteArray()).joinToString("") { "%02x".format(it) })

    private fun <T> guarded(work: () -> T): T = try {
        work()
    } catch (e: Exception) {
        throw SecretException.Unavailable(e.javaClass.simpleName)
    }

    @Synchronized
    override fun get(key: String): ByteArray? = guarded {
        val file = file(key)
        if (!file.exists()) return@guarded null
        val data = file.readBytes()
        require(data.size > 1 + IV_BYTES && data[0] == VERSION)
        val cipher = Cipher.getInstance("AES/GCM/NoPadding")
        cipher.init(Cipher.DECRYPT_MODE, this.key(), GCMParameterSpec(TAG_BITS, data, 1, IV_BYTES))
        // The name is bound in, so one account's file cannot stand in for another's.
        cipher.updateAAD(key.toByteArray())
        cipher.doFinal(data, 1 + IV_BYTES, data.size - 1 - IV_BYTES)
    }

    @Synchronized
    override fun set(key: String, secret: ByteArray) {
        try {
            guarded {
                val cipher = Cipher.getInstance("AES/GCM/NoPadding")
                cipher.init(Cipher.ENCRYPT_MODE, this.key())
                cipher.updateAAD(key.toByteArray())
                val sealed = cipher.doFinal(secret)
                val iv = cipher.iv
                check(iv.size == IV_BYTES)
                check(dir.isDirectory || dir.mkdirs())
                val target = file(key)
                val temp = File(dir, target.name + ".new")
                FileOutputStream(temp).use {
                    it.write(byteArrayOf(VERSION))
                    it.write(iv)
                    it.write(sealed)
                    it.fd.sync()
                }
                check(temp.renameTo(target))
            }
        } finally {
            secret.fill(0)
        }
    }

    @Synchronized
    override fun delete(key: String) = guarded {
        val file = file(key)
        check(!file.exists() || file.delete())
    }
}
