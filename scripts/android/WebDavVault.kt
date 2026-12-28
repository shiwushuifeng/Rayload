package com.shiwushuifeng.rayload

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.annotation.Keep
import org.json.JSONObject
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * Android Keystore + AES/GCM/NoPadding encrypted credential vault for WebDAV targets.
 * Called from Rust via JNI; secrets are never stored in plaintext config, SQLite, or WebView.
 */
@Keep
object WebDavVault {
  private const val PREFS_NAME = "rayload-webdav-vault"
  private const val KEY_VAULT = "vault"
  private const val KEYSTORE_ALIAS = "rayload.webdav.v1"
  private val lock = Any()

  private fun secretKey(): SecretKey {
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    val existing = store.getKey(KEYSTORE_ALIAS, null) as? SecretKey
    if (existing != null) return existing
    val generator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, "AndroidKeyStore")
    generator.init(
      KeyGenParameterSpec.Builder(
        KEYSTORE_ALIAS,
        KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT,
      )
        .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
        .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
        .build(),
    )
    return generator.generateKey()
  }

  private fun readMap(context: Context): JSONObject {
    val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    val encoded = prefs.getString(KEY_VAULT, null) ?: return JSONObject()
    if (encoded.isEmpty()) return JSONObject()
    val bytes = Base64.decode(encoded, Base64.NO_WRAP)
    if (bytes.size <= 12) return JSONObject()
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(128, bytes.copyOfRange(0, 12)))
    val plain = cipher.doFinal(bytes, 12, bytes.size - 12)
    return JSONObject(String(plain, Charsets.UTF_8))
  }

  private fun writeMap(context: Context, map: JSONObject): Boolean {
    val prefs = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.ENCRYPT_MODE, secretKey())
    val encrypted = cipher.iv + cipher.doFinal(map.toString().toByteArray(Charsets.UTF_8))
    return prefs.edit().putString(KEY_VAULT, Base64.encodeToString(encrypted, Base64.NO_WRAP)).commit()
  }

  @Keep
  @JvmStatic
  fun setSecret(context: Context, targetId: String, secret: String): Boolean = synchronized(lock) {
    runCatching {
      val map = readMap(context)
      if (secret.isEmpty()) {
        map.remove(targetId)
      } else {
        map.put(targetId, secret)
      }
      writeMap(context, map)
    }.getOrDefault(false)
  }

  @Keep
  @JvmStatic
  fun getSecret(context: Context, targetId: String): String = synchronized(lock) {
    runCatching {
      readMap(context).optString(targetId, "")
    }.getOrDefault("")
  }

  @Keep
  @JvmStatic
  fun hasSecret(context: Context, targetId: String): Boolean = synchronized(lock) {
    runCatching {
      readMap(context).optString(targetId, "").isNotEmpty()
    }.getOrDefault(false)
  }

  @Keep
  @JvmStatic
  fun deleteSecret(context: Context, targetId: String): Boolean = synchronized(lock) {
    runCatching {
      val map = readMap(context)
      map.remove(targetId)
      writeMap(context, map)
    }.getOrDefault(false)
  }
}
