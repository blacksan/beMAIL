package com.bemail.core.model

import kotlinx.serialization.Serializable

@Serializable
enum class TextStyleKind { BOLD, ITALIC, UNDERLINE }

/** Formatting over [start, end) of a draft body. */
@Serializable
data class StyleSpan(val start: Int, val end: Int, val style: TextStyleKind)

@Serializable
data class Quote(val author: String, val time: String, val text: String)

@Serializable
data class DraftAttachment(val name: String, val sizeBytes: Long, val uri: String)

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
)

@Serializable
enum class ComposeMode { NEW, REPLY, FORWARD }

enum class ThemeMode { SYSTEM, LIGHT, DARK }

data class Settings(val themeMode: ThemeMode = ThemeMode.SYSTEM, val wallpaperColors: Boolean = false)
