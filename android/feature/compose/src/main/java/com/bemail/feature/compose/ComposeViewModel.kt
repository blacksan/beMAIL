package com.bemail.feature.compose

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.DraftRepository
import com.bemail.core.data.MailRepository
import com.bemail.core.data.SEND_UNDO_MILLIS
import com.bemail.core.designsystem.component.Messenger
import com.bemail.core.designsystem.component.UiMessage
import com.bemail.core.model.Account
import com.bemail.core.model.Address
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.Draft
import com.bemail.core.model.DraftAttachment
import com.bemail.core.model.MailMessage
import com.bemail.core.model.Quote
import com.bemail.core.model.Validation
import com.bemail.core.ui.listTime
import java.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

data class ComposeArgs(val mode: ComposeMode, val messageId: String? = null, val draftId: String? = null) {
    val id: String
        get() = draftId ?: when (mode) {
            ComposeMode.NEW -> "new"
            ComposeMode.REPLY -> "reply-$messageId"
            ComposeMode.FORWARD -> "forward-$messageId"
        }
}

enum class Field { TO, CC, BCC }

data class ComposeState(
    val draft: Draft? = null,
    val accounts: List<Account> = emptyList(),
    val saved: Boolean = false,
    val error: String? = null,
) {
    val from: Account? get() = accounts.firstOrNull { it.id == draft?.accountId }
}

private val Draft.isBlank: Boolean
    get() = to.isEmpty() && cc.isEmpty() && bcc.isEmpty() && toInput.isBlank() && ccInput.isBlank() && bccInput.isBlank() &&
        subject.isBlank() && body.isBlank() && attachments.isEmpty()

private fun prefixed(prefix: String, subject: String) =
    if (subject.startsWith(prefix, ignoreCase = true)) subject else "$prefix $subject"

class ComposeViewModel(
    private val args: ComposeArgs,
    private val repository: MailRepository,
    private val drafts: DraftRepository,
    private val messenger: Messenger,
    private val clock: Clock,
    /** Outlives the screen, so the last keystrokes are still saved after leaving it. */
    private val appScope: CoroutineScope,
) : ViewModel() {
    private val _state = MutableStateFlow(ComposeState())
    val state: StateFlow<ComposeState> = _state.asStateFlow()
    private var saveJob: Job? = null
    private var dirty = false

    init {
        viewModelScope.launch {
            val accounts = repository.observeAccounts().first()
            val existing = drafts.get(args.id)
            val draft = existing ?: start(accounts)
            _state.value = ComposeState(draft, accounts, saved = existing != null)
        }
    }

    private suspend fun start(accounts: List<Account>): Draft {
        val source = args.messageId?.let { repository.observeMessage(it).first() }
        val accountId = source?.summary?.accountId ?: accounts.first().id
        val empty = Draft(id = args.id, accountId = accountId)
        if (source == null) return empty
        return when (args.mode) {
            ComposeMode.REPLY -> empty.copy(
                to = listOf(source.summary.from.email),
                subject = prefixed("Re:", source.summary.subject),
                quote = quote(source),
            )
            ComposeMode.FORWARD -> empty.copy(
                subject = prefixed("Fwd:", source.summary.subject),
                quote = quote(source),
                attachments = source.attachments.map { DraftAttachment(it.name, it.sizeBytes, it.id) },
            )
            ComposeMode.NEW -> empty
        }
    }

    private fun quote(message: MailMessage) = Quote(
        author = message.summary.from.name,
        time = listTime(message.summary.sentAt, clock.instant(), clock.zone),
        text = message.bodyText,
    )

    fun contact(email: String): Address = repository.contact(email) ?: Address(email, email)

    fun update(change: (Draft) -> Draft) {
        val before = _state.value.draft ?: return
        val after = change(before)
        if (after == before) return
        dirty = true
        _state.update { it.copy(draft = after, saved = false, error = null) }
        saveJob?.cancel()
        saveJob = appScope.launch {
            delay(400)
            persist(after)
        }
    }

    private suspend fun persist(draft: Draft) {
        if (draft.isBlank) drafts.delete(draft.id) else drafts.save(draft)
        _state.update { if (it.draft == draft && !draft.isBlank) it.copy(saved = true) else it }
    }

    /** Saves at once; called when the screen is left or the app goes to the background. */
    fun flush() {
        if (!dirty) return
        val draft = _state.value.draft ?: return
        dirty = false
        saveJob?.cancel()
        saveJob = appScope.launch { persist(draft) }
    }

    /** Recipient text: a comma, semicolon or space after an address turns it into a chip. */
    fun type(field: Field, text: String) {
        if (text.isNotEmpty() && text.last() in ",; " && Validation.isEmail(text.dropLast(1).trim())) {
            commit(field, text.dropLast(1))
        } else {
            update {
                when (field) {
                    Field.TO -> it.copy(toInput = text)
                    Field.CC -> it.copy(ccInput = text)
                    Field.BCC -> it.copy(bccInput = text)
                }
            }
        }
    }

    fun commit(field: Field, text: String) {
        val address = text.trim()
        if (!Validation.isEmail(address)) return
        update {
            when (field) {
                Field.TO -> it.copy(to = (it.to + address).distinct(), toInput = "")
                Field.CC -> it.copy(cc = (it.cc + address).distinct(), ccInput = "")
                Field.BCC -> it.copy(bcc = (it.bcc + address).distinct(), bccInput = "")
            }
        }
    }

    fun remove(field: Field, email: String) = update {
        when (field) {
            Field.TO -> it.copy(to = it.to - email)
            Field.CC -> it.copy(cc = it.cc - email)
            Field.BCC -> it.copy(bcc = it.bcc - email)
        }
    }

    fun attach(attachment: DraftAttachment) = update { it.copy(attachments = it.attachments + attachment) }

    fun discard() {
        val draft = _state.value.draft ?: return
        dirty = false
        saveJob?.cancel()
        appScope.launch { drafts.delete(draft.id) }
        if (draft.isBlank) return
        messenger.show(
            UiMessage("Draft discarded", "Undo", millis = 6_000) { appScope.launch { drafts.save(draft) } },
        )
    }

    /**
     * Queues the message and returns true, or explains what is wrong and returns false. [reopen] is called with the
     * draft id if the user takes the send back.
     */
    fun send(reopen: (String) -> Unit): Boolean {
        var draft = _state.value.draft ?: return false
        for (field in Field.entries) {
            val pending = when (field) {
                Field.TO -> draft.toInput
                Field.CC -> draft.ccInput
                Field.BCC -> draft.bccInput
            }.trim()
            if (pending.isEmpty()) continue
            if (!Validation.isEmail(pending)) {
                _state.update { it.copy(error = "“$pending” is not an email address") }
                return false
            }
            commit(field, pending)
            draft = _state.value.draft ?: return false
        }
        if (draft.to.isEmpty() && draft.cc.isEmpty() && draft.bcc.isEmpty()) {
            _state.update { it.copy(error = "Add at least one recipient") }
            return false
        }
        dirty = false
        saveJob?.cancel()
        // A new message leaves the "new" slot at once, so composing again during the undo window starts clean.
        val original = draft.id
        val message = if (original == "new") draft.copy(id = "new-${clock.millis()}") else draft
        appScope.launch {
            if (message.id != original) drafts.delete(original)
            repository.queueSend(message)
        }
        messenger.show(
            UiMessage("Demo mail: nothing really leaves this phone", "Undo", millis = SEND_UNDO_MILLIS - 200) {
                if (repository.cancelSend(message.id)) reopen(message.id)
            },
        )
        return true
    }
}
