package com.bemail.app.update

import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull

/** A published version and the file that installs it. */
data class Release(val version: String, val url: String, val size: Long, val sha256: String)

/** Reads GitHub's list of releases. Desktop versions are in the same list, under other tags. */
object Releases {
    private const val TAG = "android-v"
    private const val MAX_SIZE = 200L * 1024 * 1024
    private val version = Regex("[0-9]{1,6}(\\.[0-9]{1,6}){2}")
    private val sha256 = Regex("sha256:([0-9a-f]{64})")

    /**
     * The newest full release whose file lies under [downloads], or null. One without a fingerprint is passed over:
     * its download could not be checked.
     */
    fun newest(json: String, downloads: String): Release? {
        val all = try {
            Json.parseToJsonElement(json) as? JsonArray
        } catch (e: SerializationException) {
            null
        } ?: return null
        return all.filterIsInstance<JsonObject>().mapNotNull { read(it, downloads) }.maxWithOrNull { a, b -> compare(a.version, b.version) }
    }

    private fun read(release: JsonObject, downloads: String): Release? {
        fun JsonObject.text(key: String) = (this[key] as? kotlinx.serialization.json.JsonPrimitive)?.contentOrNull
        fun flag(key: String) = release[key]?.jsonPrimitive?.booleanOrNull != false
        if (flag("draft") || flag("prerelease")) return null
        val name = release.text("tag_name")?.takeIf { it.startsWith(TAG) }?.removePrefix(TAG)?.takeIf(version::matches) ?: return null
        val asset = (release["assets"] as? JsonArray).orEmpty().filterIsInstance<JsonObject>()
            .firstOrNull { it.text("name") == "beMAIL-$name.apk" } ?: return null
        val url = asset.text("browser_download_url")?.takeIf { it.startsWith(downloads, ignoreCase = true) } ?: return null
        val size = asset["size"]?.jsonPrimitive?.longOrNull?.takeIf { it in 1..MAX_SIZE } ?: return null
        val sum = asset.text("digest")?.let(sha256::matchEntire)?.groupValues?.get(1) ?: return null
        return Release(name, url, size, sum)
    }

    fun isNewer(candidate: String, current: String): Boolean = compare(candidate, current) > 0

    /** By number, not by letter: 1.10.0 is newer than 1.9.0. What follows a dash is ignored. */
    private fun compare(a: String, b: String): Int {
        fun parts(v: String) = v.substringBefore('-').split('.').map { it.toIntOrNull() ?: 0 }
        val (x, y) = parts(a) to parts(b)
        for (i in 0 until maxOf(x.size, y.size)) {
            val order = x.getOrElse(i) { 0 }.compareTo(y.getOrElse(i) { 0 })
            if (order != 0) return order
        }
        return 0
    }
}
