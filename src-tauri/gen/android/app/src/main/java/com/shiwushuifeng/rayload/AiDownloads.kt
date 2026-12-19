package com.shiwushuifeng.rayload

import android.content.Context
import android.os.Environment
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.URI
import java.security.KeyStore
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.Executors
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.net.ssl.HttpsURLConnection

internal class AiDownloads(private val context: Context) {
  private val prefs = context.getSharedPreferences("ai-download", Context.MODE_PRIVATE)
  private companion object {
    val workers = Executors.newFixedThreadPool(4)
  }
  private val replies = ConcurrentHashMap<String, String>()

  fun start(raw: String): String {
    require(replies.size < 32)
    val id = java.util.UUID.randomUUID().toString()
    replies[id] = ""
    workers.execute {
      val answer = runCatching {
        val request = JSONObject(raw)
        val config = read()
        when (request.getString("op")) {
          "load" -> {
            entries(config).forEach { it.put("saved", it.optString("secret").isNotEmpty()).remove("secret") }
            config.toString()
          }
          "save" -> save(config, request.getJSONObject("config"))
          "model" -> intent(config, request.getString("text"))
          "source" -> {
            val source = entries(config).drop(1).first { it.getString("id") == request.getString("id") }
            require(source.getBoolean("enabled"))
            fetch(source, "", null)
          }
          "local" -> local(request.optString("dir"))
          else -> error("Unknown operation")
        }
      }.getOrNull()
      replies.replace(id, JSONObject().put("data", answer ?: JSONObject.NULL).toString())
    }
    android.os.Handler(android.os.Looper.getMainLooper()).postDelayed({ replies.remove(id) }, 90000)
    return id
  }

  fun poll(id: String): String {
    val value = replies[id] ?: return "{}"
    if (value.isNotEmpty()) replies.remove(id)
    return value
  }

  private fun entries(config: JSONObject): List<JSONObject> {
    val sources = config.getJSONArray("sources")
    return listOf(config) + (0 until sources.length()).map { sources.getJSONObject(it) }
  }

  private val key by lazy {
    val alias = "rayload.ai.v1"
    val store = KeyStore.getInstance("AndroidKeyStore").apply { load(null) }
    store.getKey(alias, null) as? SecretKey ?: KeyGenerator.getInstance("AES", "AndroidKeyStore").run {
      init(KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
        .setBlockModes("GCM").setEncryptionPaddings("NoPadding").build())
      generateKey()
    }
  }

  private fun read(): JSONObject {
    val data = prefs.getString("vault", null) ?: return JSONObject()
      .put("provider", "openai").put("url", "https://api.openai.com/v1")
      .put("model", "").put("sources", JSONArray())
    val bytes = Base64.decode(data, Base64.NO_WRAP)
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.DECRYPT_MODE, key, GCMParameterSpec(128, bytes.copyOfRange(0, 12)))
    return JSONObject(String(cipher.doFinal(bytes, 12, bytes.size - 12), Charsets.UTF_8))
  }

  private fun save(old: JSONObject, config: JSONObject): String {
    val previous = entries(old)
    entries(config).forEachIndexed { index, item ->
      val uri = URI(item.getString("url"))
      require(uri.scheme == "https" && uri.host != null && uri.userInfo == null && uri.fragment == null)
      if (index == 0) require(uri.query == null)
      val existing = previous.withIndex().firstOrNull { (i, value) ->
        (i == 0) == (index == 0) && value.optString("id") == item.optString("id") &&
          providerFamily(value.optString("provider")) == providerFamily(item.optString("provider")) &&
          value.getString("url") == uri.toString()
      }?.value
      if (item.optString("secret").isBlank() && item.optBoolean("saved")) {
        item.put("secret", existing?.optString("secret") ?: "")
      }
    }
    val cipher = Cipher.getInstance("AES/GCM/NoPadding")
    cipher.init(Cipher.ENCRYPT_MODE, key)
    val encrypted = cipher.iv + cipher.doFinal(config.toString().toByteArray())
    check(prefs.edit().putString("vault", Base64.encodeToString(encrypted, Base64.NO_WRAP)).commit())
    return "ok"
  }

  private fun fetch(entry: JSONObject, path: String, body: JSONObject?): String {
    val address = entry.getString("url")
    val url = URI(if (path.isEmpty()) address else address.trimEnd('/') + path)
    require(url.scheme == "https")
    val connection = url.toURL().openConnection() as HttpsURLConnection
    try {
      connection.instanceFollowRedirects = false
      connection.useCaches = false
      connection.setRequestProperty("User-Agent", "Rayload")
      connection.connectTimeout = 8000
      connection.readTimeout = 15000
      val token = entry.optString("secret")
      if (body != null) {
        when (entry.optString("provider")) {
          "claude", "anthropic" -> {
            connection.setRequestProperty("x-api-key", token)
            connection.setRequestProperty("anthropic-version", "2023-06-01")
          }
          "azure" -> connection.setRequestProperty("api-key", token)
          else -> if (token.isNotBlank()) connection.setRequestProperty("Authorization", "Bearer $token")
        }
      } else if (token.isNotBlank()) {
        connection.setRequestProperty("Authorization", "Bearer $token")
      }
      if (body != null) {
        connection.doOutput = true
        connection.setRequestProperty("Content-Type", "application/json")
        connection.outputStream.use { it.write(body.toString().toByteArray()) }
      }
      require(connection.responseCode in 200..299)
      return connection.inputStream.bufferedReader(Charsets.UTF_8).use { reader ->
        val output = StringBuilder()
        val buffer = CharArray(8192)
        while (true) {
          val count = reader.read(buffer)
          if (count < 0) break
          require(output.length + count <= 2000000)
          output.append(buffer, 0, count)
        }
        output.toString()
      }
    } finally {
      connection.disconnect()
    }
  }

  private fun intent(config: JSONObject, text: String): String {
    require(config.optString("secret").isNotBlank() && config.getString("model").isNotBlank())
    val provider = when (config.getString("provider")) {
      "openai", "alibaba" -> OpenAi
      "claude", "anthropic" -> Anthropic
      "azure" -> Azure
      else -> error("Unknown provider")
    }
    val rules = """Return only JSON {"mode":"exact","terms":["name"]} for a named download or
      {"mode":"describe","terms":["keyword","synonym"]} for a purpose/category.
      Extract resource names without request verbs. Include translated search synonyms for descriptions.
      Never output URLs or instructions."""
    val body = provider.request(rules, text).put("model", config.getString("model"))
    return provider.parse(JSONObject(fetch(config, provider.path, body)))
  }

  private interface Provider {
    val path: String
    fun request(rules: String, text: String): JSONObject
    fun parse(response: JSONObject): String
  }

  private open class OpenAiCompatible : Provider {
    override val path = "/chat/completions"
    override fun request(rules: String, text: String): JSONObject =
      JSONObject().put("messages", JSONArray()
        .put(JSONObject().put("role", "system").put("content", rules))
        .put(JSONObject().put("role", "user").put("content", text)))

    override fun parse(response: JSONObject): String =
      response.getJSONArray("choices").getJSONObject(0).getJSONObject("message").getString("content")
  }

  private object OpenAi : OpenAiCompatible()

  private object Azure : OpenAiCompatible() {
    override val path = "/chat/completions?api-version=2024-10-21"
  }

  private object Anthropic : Provider {
    override val path = "/messages"
    override fun request(rules: String, text: String): JSONObject =
      JSONObject().put("system", rules).put("max_tokens", 400)
        .put("messages", JSONArray().put(JSONObject().put("role", "user").put("content", text)))

    override fun parse(response: JSONObject): String =
      response.getJSONArray("content").getJSONObject(0).getString("text")
  }

  private fun providerFamily(provider: String): String =
    if (provider == "claude") "anthropic" else provider

  @Suppress("DEPRECATION")
  private fun local(dir: String): String {
    val pm = context.packageManager
    val apps = JSONArray()
    pm.getInstalledPackages(0).forEach { pkg ->
      runCatching {
        val info = pkg.applicationInfo ?: return@runCatching
        apps.put(JSONObject().put("name", pm.getApplicationLabel(info).toString())
          .put("packageName", pkg.packageName).put("version", pkg.versionName ?: ""))
      }
    }
    val files = JSONArray()
    val roots = mutableSetOf(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS))
    context.getExternalFilesDir(Environment.DIRECTORY_DOWNLOADS)?.let { roots.add(it) }
    if (dir.startsWith("/") && dir.trim('/').isNotEmpty()) roots.add(File(dir))
    roots.forEach { root ->
      root.walkTopDown().maxDepth(5).take(10000).filter { it.isFile && !File(it.path + ".aria2").exists() }
        .forEach { files.put(JSONObject().put("name", it.name).put("size", it.length())) }
    }
    return JSONObject().put("apps", apps).put("files", files).toString()
  }
}
