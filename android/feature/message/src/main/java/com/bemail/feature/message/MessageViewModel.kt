package com.bemail.feature.message

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.UiMessage
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailMessage
import com.bemail.core.ui.MessageRowModel
import com.bemail.core.ui.listTime
import com.bemail.core.ui.moveWithUndo
import java.time.Clock
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn

data class MessageState(
    val message: MailMessage? = null,
    val place: String = "",
    val time: String = "",
    val recipients: String = "",
    val earlier: List<MessageRowModel> = emptyList(),
    val folders: List<Folder> = emptyList(),
)

internal fun recipientsLine(message: MailMessage): String {
    val others = message.to.size + message.cc.size - 1
    val first = message.to.firstOrNull()?.name ?: return ""
    val who = if (first == "You") "you" else first
    return when {
        others <= 0 -> "to $who"
        others == 1 -> "to $who and 1 other"
        else -> "to $who and $others others"
    }
}

class MessageViewModel(
    private val id: String,
    private val repository: MailRepository,
    private val clock: Clock,
    private val messenger: Messenger,
) : ViewModel() {
    init {
        repository.setRead(id, true)
    }

    val state = combine(
        repository.observeMessage(id),
        repository.observeConversation(id),
        repository.observeAccounts(),
        repository.observeFolders(),
    ) { message, conversation, accounts, folders ->
        if (message == null) return@combine MessageState()
        val summary = message.summary
        val account = accounts.firstOrNull { it.id == summary.accountId }?.name.orEmpty()
        val folder = folders.firstOrNull { it.id == summary.folderId }?.name.orEmpty()
        MessageState(
            message = message,
            place = "$account · $folder",
            time = listTime(summary.sentAt, clock.instant(), clock.zone),
            recipients = recipientsLine(message),
            earlier = conversation.filter { it.sentAt < summary.sentAt }.map {
                MessageRowModel(
                    it.id, it.from, it.subject, it.preview, listTime(it.sentAt, clock.instant(), clock.zone),
                    it.unread, it.starred, it.hasAttachments,
                )
            },
            folders = folders.filter { it.accountId == summary.accountId && it.id != summary.folderId },
        )
    }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), MessageState())

    fun toggleStar() {
        val starred = state.value.message?.summary?.starred ?: return
        repository.setStarred(id, !starred)
    }

    fun archive() = repository.moveWithUndo(messenger, id, FolderRole.ARCHIVE)

    fun delete() = repository.moveWithUndo(messenger, id, FolderRole.TRASH)

    fun moveTo(folder: Folder) {
        val undo = repository.moveToFolder(id, folder.id) ?: return
        messenger.show(UiMessage("Moved to ${folder.name}", "Undo", millis = 6_000) { repository.undo(undo) })
    }

    fun download() = messenger.show("Demo attachment: there is no file to download")
}
