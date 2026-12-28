package com.bemail.app

import androidx.navigation3.runtime.NavKey
import com.bemail.core.model.AccountKind
import com.bemail.core.model.ComposeMode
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
data class MessageKey(val id: String) : NavKey

@Serializable
data class ComposeKey(val mode: ComposeMode, val messageId: String? = null, val draftId: String? = null) : NavKey

@Serializable
data class FolderKey(val folderId: String, val title: String) : NavKey

@Serializable
data object AddProviderKey : NavKey

@Serializable
data class SignInKey(val kind: AccountKind) : NavKey

@Serializable
data class AddAccountKey(val kind: AccountKind) : NavKey

@Serializable
data object LicencesKey : NavKey
