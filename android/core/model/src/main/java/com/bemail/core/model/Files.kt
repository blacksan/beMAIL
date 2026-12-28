package com.bemail.core.model

/** A file name from a mail or another app, made safe to create: no folders, no control or reserved characters. */
fun safeFileName(name: String, fallback: String = "attachment"): String {
    var clean = name.substringAfterLast('/').substringAfterLast('\\')
        .filterNot { it.isISOControl() || it in "\u202a\u202b\u202c\u202d\u202e\u2066\u2067\u2068\u2069" }
        .map { if (it in "<>:\"|?*") '_' else it }
        .joinToString("")
        .trim().trim('.').trim()
    if (clean.isEmpty()) clean = fallback
    // File systems limit names in bytes; keep the extension.
    if (clean.toByteArray().size > 120) {
        val extension = clean.substringAfterLast('.', "").take(12)
        var stem = clean.substringBeforeLast('.')
        while (stem.toByteArray().size > 100) stem = stem.dropLast(1)
        clean = if (extension.isEmpty()) stem else "$stem.$extension"
    }
    return clean
}
