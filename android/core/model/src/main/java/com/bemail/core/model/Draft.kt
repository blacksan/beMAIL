package com.bemail.core.model

import kotlinx.serialization.Serializable

@Serializable
enum class TextStyleKind { BOLD, ITALIC, UNDERLINE }

/** Formatting over [start, end) of a draft body. */
@Serializable
data class StyleSpan(val start: Int, val end: Int, val style: TextStyleKind)

@Serializable
data class Quote(val author: String, val time: String, val text: String)

/** [uri] is a file in the app's own storage. */
@Serializable
data class DraftAttachment(val name: String, val sizeBytes: Long, val uri: String)

@Serializable
enum class ComposeMode { NEW, REPLY, REPLY_ALL, FORWARD }

@Serializable
data class Draft(
    val id: String,
    val accountId: String,
    val to: List<String> = emptyList(),
    val cc: List<String> = emptyList(),
    val bcc: List<String> = emptyList(),
    /** Text typed in a recipient field that is not yet an address chip. */
    val toInput: String = "",
    val ccInput: String = "",
    val bccInput: String = "",
    val subject: String = "",
    val body: String = "",
    val spans: List<StyleSpan> = emptyList(),
    val quote: Quote? = null,
    val attachments: List<DraftAttachment> = emptyList(),
    val mode: ComposeMode = ComposeMode.NEW,
    /** The message replied to or forwarded. */
    val sourceId: String? = null,
    /** The mail engine's id, once it holds a copy. */
    val engineId: Long? = null,
    /** Why it came back from the outbox. */
    val error: String? = null,
    /** It may already have been delivered: ask before sending it again. */
    val maybeSent: Boolean = false,
)

enum class ThemeMode { SYSTEM, LIGHT, DARK }

data class Settings(
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    val wallpaperColors: Boolean = false,
    /** Minutes between checks in the background; 0 for never. */
    val checkMinutes: Int = 15,
    /** Look for a new beMAIL when it is opened. */
    val autoUpdate: Boolean = true,
    /** Suggest recipients from the mail server's contacts and directory too. */
    val searchDirectory: Boolean = true,
)
