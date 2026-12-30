package com.bemail.feature.message

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.MailRepository
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.UiMessage
import com.bemail.core.model.Account
import com.bemail.core.model.Attachment
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MessageSummary
import com.bemail.core.ui.MessageRowModel
import com.bemail.core.ui.fullTime
import com.bemail.core.ui.listTime
import com.bemail.core.ui.moveWithUndo
import com.bemail.core.ui.reporting
import java.time.Clock
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class MessageState(
    val loading: Boolean = true,
    /** Why the message could not be read; it can be tried again. */
    val failure: String? = null,
    /** It was deleted or moved away on the server. */
    val gone: Boolean = false,
    val message: MailMessage? = null,
    val place: String = "",
    val time: String = "",
    val fullTime: String = "",
    val recipients: String = "",
    /** The sanitised HTML body; null for a plain one. */
    val html: RenderedMail? = null,
    val showPictures: Boolean = false,
    val originalColours: Boolean = false,
    val earlier: List<MessageRowModel> = emptyList(),
    val folders: List<Folder> = emptyList(),
    val inTrash: Boolean = false,
    val inSpam: Boolean = false,
    val canReplyAll: Boolean = false,
    /** The attachment being fetched. */
    val busy: String? = null,
    val confirmDelete: Boolean = false,
)

internal fun recipientsLine(message: MailMessage, ownEmail: String = ""): String {
    val all = message.to + message.cc
    val first = all.firstOrNull() ?: return ""
    val others = all.size - 1
    val who = if (first.name == "You" || first.email.equals(ownEmail, ignoreCase = true)) "you" else first.name.ifBlank { first.email }
    return when {
        others <= 0 -> "to $who"
        others == 1 -> "to $who and 1 other"
        else -> "to $who and $others others"
    }
}

/** Whether anyone but the sender and [ownEmail] got the message, so that a reply can go to more than one. */
internal fun hasOthers(message: MailMessage, ownEmail: String): Boolean {
    val known = message.replyTo.ifEmpty { listOf(message.summary.from) }.map { it.email.lowercase() } + ownEmail.lowercase()
    return (message.to + message.cc).any { it.email.lowercase() !in known }
}

/** What is read from the repository about the open message. */
private data class Content(
    val loading: Boolean = true,
    val failure: String? = null,
    val gone: Boolean = false,
    val message: MailMessage? = null,
    val folderId: String = "",
    val conversation: List<MessageSummary> = emptyList(),
    val html: RenderedMail? = null,
    val showPictures: Boolean = false,
    val originalColours: Boolean = false,
    val busy: String? = null,
    val confirmDelete: Boolean = false,
)

class MessageViewModel(
    private val id: String,
    private val repository: MailRepository,
    private val clock: Clock,
    private val messenger: Messenger,
    /** Outlives the screen: actions finish and can be undone after it closes. */
    private val scope: CoroutineScope,
    private val renderer: HtmlRenderer? = null,
    private val attachments: AttachmentHandler? = null,
    private var colours: MailColours? = null,
    private val renderOn: CoroutineDispatcher = Dispatchers.Default,
) : ViewModel() {
    private val content = MutableStateFlow(Content())

    val state = combine(content, repository.observeAccounts(), repository.observeFolders(), ::toState)
        .stateIn(viewModelScope, SharingStarted.Eagerly, MessageState())

    init {
        load()
        viewModelScope.launch { repository.observeChanges().drop(1).collect { update() } }
    }

    private fun toState(c: Content, accounts: List<Account>, folders: List<Folder>): MessageState {
        val message = c.message
            ?: return MessageState(loading = c.loading, failure = c.failure, gone = c.gone)
        val summary = message.summary
        val account = accounts.firstOrNull { it.id == summary.accountId }
        val folder = folders.firstOrNull { it.id == c.folderId }
        return MessageState(
            loading = false,
            gone = c.gone,
            message = message,
            place = listOfNotNull(account?.name, folder?.name).joinToString(" · "),
            time = listTime(summary.sentAt, clock.instant(), clock.zone),
            fullTime = fullTime(summary.sentAt, clock.zone),
            recipients = recipientsLine(message, account?.email.orEmpty()),
            html = c.html,
            showPictures = c.showPictures,
            originalColours = c.originalColours,
            earlier = c.conversation.filter { it.id != id && it.sentAt < summary.sentAt }.map {
                MessageRowModel(
                    it.id, it.from, it.subject, it.preview, listTime(it.sentAt, clock.instant(), clock.zone),
                    it.unread, it.starred, it.hasAttachments,
                )
            },
            folders = folders.filter { it.accountId == summary.accountId && it.id != c.folderId && it.role != FolderRole.DRAFTS },
            inTrash = folder?.role == FolderRole.TRASH,
            inSpam = folder?.role == FolderRole.SPAM,
            canReplyAll = hasOthers(message, account?.email.orEmpty()),
            busy = c.busy,
            confirmDelete = c.confirmDelete,
        )
    }

    fun load() {
        content.value = Content()
        viewModelScope.launch {
            try {
                val message = repository.message(id)
                if (message == null) {
                    content.value = Content(loading = false, gone = true)
                    return@launch
                }
                content.value = Content(
                    loading = false,
                    message = message,
                    folderId = repository.folderOf(id).orEmpty(),
                    conversation = repository.conversation(id),
                    html = render(message, allowRemote = false),
                )
                if (message.summary.unread) repository.setRead(id, true)
            } catch (e: MailFailure) {
                content.update { it.copy(loading = false, failure = if (it.message == null) e.message else null) }
                if (content.value.message != null) messenger.show(e.message)
            }
        }
    }

    private suspend fun render(message: MailMessage, allowRemote: Boolean): RenderedMail? {
        val html = message.bodyHtml ?: return null
        val renderer = renderer ?: return null
        val colours = colours.takeUnless { content.value.originalColours }
        return withContext(renderOn) { renderer.render(html, allowRemote, colours) }
    }

    /** Takes in changes to the flags and the folder, keeping the body on screen. */
    private suspend fun update() {
        val old = content.value.message ?: return
        try {
            val summary = repository.rows(listOf(id)).firstOrNull()
            if (summary == null) {
                content.update { it.copy(gone = true) }
                return
            }
            val folderId = repository.folderOf(id).orEmpty()
            val conversation = repository.conversation(id)
            content.update { it.copy(message = old.copy(summary = summary), folderId = folderId, conversation = conversation) }
        } catch (e: MailFailure) {
            messenger.show(e.message)
        }
    }

    fun showPictures() {
        val message = content.value.message ?: return
        viewModelScope.launch {
            val html = render(message, allowRemote = true)
            content.update { it.copy(html = html, showPictures = true) }
        }
    }

    /** The app's theme changed while the message was open. */
    fun recolour(new: MailColours) {
        if (new == colours) return
        colours = new
        renderAgain()
    }

    /** Between the app's colours and those the mail was written with. */
    fun toggleOriginalColours() {
        content.update { it.copy(originalColours = !it.originalColours) }
        renderAgain()
    }

    private fun renderAgain() {
        val message = content.value.message ?: return
        viewModelScope.launch {
            val html = render(message, allowRemote = content.value.showPictures)
            content.update { it.copy(html = html) }
        }
    }

    fun toggleStar() {
        val starred = content.value.message?.summary?.starred ?: return
        scope.reporting(messenger) { repository.setStarred(id, !starred) }
    }

    fun markUnread() = scope.reporting(messenger) { repository.setRead(id, false) }

    fun archive() = repository.moveWithUndo(scope, messenger, id, FolderRole.ARCHIVE)

    fun spam(inSpam: Boolean) =
        repository.moveWithUndo(scope, messenger, id, if (inSpam) FolderRole.INBOX else FolderRole.SPAM)

    /** True if the message went to the trash; from the trash it first asks. */
    fun delete(): Boolean {
        if (state.value.inTrash) {
            content.update { it.copy(confirmDelete = true) }
            return false
        }
        repository.moveWithUndo(scope, messenger, id, FolderRole.TRASH)
        return true
    }

    /** True if it is being deleted for good. */
    fun confirmDelete(yes: Boolean): Boolean {
        content.update { it.copy(confirmDelete = false) }
        if (yes) scope.reporting(messenger) { repository.deleteForever(id) }
        return yes
    }

    fun moveTo(folder: Folder) {
        scope.reporting(messenger) {
            val undo = repository.moveToFolder(id, folder.id) ?: return@reporting
            messenger.show(
                UiMessage("Moved to ${folder.name}", "Undo", millis = 6_000) {
                    scope.reporting(messenger) { repository.undo(undo) }
                },
            )
        }
    }

    fun open(attachment: Attachment) = withAttachment(attachment) { it.open(id, attachment) }

    fun save(attachment: Attachment, destination: String) = withAttachment(attachment) {
        it.save(id, attachment, destination)
        messenger.show("Saved ${attachment.name}")
    }

    private fun withAttachment(attachment: Attachment, work: suspend (AttachmentHandler) -> Unit) {
        val handler = attachments
        if (handler == null) {
            messenger.show("Attachments cannot be opened here")
            return
        }
        if (content.value.busy != null) return
        content.update { it.copy(busy = attachment.id) }
        viewModelScope.launch {
            try {
                work(handler)
            } catch (e: MailFailure) {
                messenger.show(e.message)
            } finally {
                content.update { it.copy(busy = null) }
            }
        }
    }
}
