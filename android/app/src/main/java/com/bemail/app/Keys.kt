package com.bemail.app

import androidx.navigation3.runtime.NavKey
import com.bemail.core.model.AccountKind
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.EditScope
import kotlinx.serialization.Serializable

@Serializable
data object InboxKey : NavKey

@Serializable
data object StarredKey : NavKey

@Serializable
data object FoldersKey : NavKey

@Serializable
data object AccountsKey : NavKey

@Serializable
data object MoreKey : NavKey

@Serializable
data object WelcomeKey : NavKey

@Serializable
data class MessageKey(val id: String) : NavKey

@Serializable
data class ComposeKey(val mode: ComposeMode, val messageId: String? = null, val draftId: String? = null) : NavKey

@Serializable
data class FolderKey(val folderId: String, val title: String) : NavKey

@Serializable
data object AddProviderKey : NavKey

@Serializable
data class SignInKey(val kind: AccountKind) : NavKey

/**
 * The account form: new, prefilled for Gmail with an app password, changing [accountId], or filled in with the account at
 * [position] of a scanned [code].
 */
@Serializable
data class AddAccountKey(
    val kind: AccountKind,
    val gmail: Boolean = false,
    val accountId: String? = null,
    val code: String? = null,
    val position: Int = 0,
) : NavKey

/** Shows this device's accounts as a code. */
@Serializable
data object ShareKey : NavKey

@Serializable
data object ScanKey : NavKey

/** What a scanned code holds. */
@Serializable
data class ImportKey(val code: String) : NavKey

@Serializable
data object CalendarKey : NavKey

@Serializable
data class EventKey(val eventId: Long, val occurrence: Long) : NavKey

/** The event editor: a new event on [day] when [eventId] is null. */
@Serializable
data class EditEventKey(
    val eventId: Long? = null,
    val occurrence: Long = 0,
    val scope: EditScope = EditScope.ALL,
    val day: String? = null,
) : NavKey

/** Which calendars there are and are shown. */
@Serializable
data object CalendarsKey : NavKey
