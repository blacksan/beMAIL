package com.bemail.feature.compose

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.bemail.core.data.AttachmentStaging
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
import com.bemail.core.model.MailFailure
import com.bemail.core.model.MailMessage
import com.bemail.core.model.Quote
import com.bemail.core.model.Validation
import com.bemail.core.ui.fullTime
import com.bemail.core.ui.reporting
import java.time.Clock
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

data class ComposeArgs(val mode: ComposeMode, val messageId: String? = null, val draftId: String? = null) {
    val id: String
        get() = draftId ?: when (mode) {
            ComposeMode.NEW -> "new"
            ComposeMode.REPLY -> "reply-$messageId"
            ComposeMode.REPLY_ALL -> "replyall-$messageId"
            ComposeMode.FORWARD -> "forward-$messageId"
        }
}

enum class Field { TO, CC, BCC }

/** People to offer under [field], for what had been [typed] when they were looked up. */
data class Suggestions(val field: Field, val typed: String, val people: List<Address>)

private const val MAX_SUGGESTIONS = 5
/** Those only the server knows come after, so that they do not push out anyone from the user's own mail. */
private const val MAX_FROM_DIRECTORY = 3
internal const val SUGGEST_DELAY_MS = 80L
/** Longer, as the server is asked. */
internal const val DIRECTORY_DELAY_MS = 220L

/** Whether a word of the name or the address begins with [typed]. */
private fun Address.matches(typed: String): Boolean =
    listOf(name, email).any { text ->
        text.startsWith(typed, ignoreCase = true) ||
            text.indices.any { i -> i > 0 && !text[i - 1].isLetterOrDigit() && text.startsWith(typed, i, ignoreCase = true) }
    }

data class ComposeState(
    val draft: Draft? = null,
    val accounts: List<Account> = emptyList(),
    val saved: Boolean = false,
    val error: String? = null,
    /** A file is being copied in. */
    val attaching: Boolean = false,
    /** Being handed to the outbox. */
    val sending: Boolean = false,
    /** It is in the outbox: the screen can close. */
    val closed: Boolean = false,
    /** It may have been sent before, so sending again is asked first. */
    val confirmResend: Boolean = false,
    val suggestions: Suggestions? = null,
) {
    val from: Account? get() = accounts.firstOrNull { it.id == draft?.accountId }
}

private val Draft.isBlank: Boolean
    get() = to.isEmpty() && cc.isEmpty() && bcc.isEmpty() && toInput.isBlank() && ccInput.isBlank() && bccInput.isBlank() &&
        subject.isBlank() && body.isBlank() && attachments.isEmpty()

private fun prefixed(prefix: String, subject: String) =
    if (subject.startsWith(prefix, ignoreCase = true)) subject else "$prefix $subject"

/** Who a reply goes to: the To and Cc of the new message, never including [own]. */
internal fun replyRecipients(source: MailMessage, own: String, all: Boolean): Pair<List<String>, List<String>> {
    fun notOwn(list: List<String>) = list.filter { !it.equals(own, ignoreCase = true) }.distinctBy { it.lowercase() }
    val sender = source.replyTo.ifEmpty { listOf(source.summary.from) }.map { it.email }
    // Replying to a message of one's own continues with whoever it was sent to.
    val to = notOwn(sender).ifEmpty { notOwn(source.to.map { it.email }) }.ifEmpty { sender }
    if (!all) return to to emptyList()
    val everyone = notOwn(to + source.to.map { it.email })
    val cc = notOwn(source.cc.map { it.email }).filter { c -> everyone.none { it.equals(c, ignoreCase = true) } }
    return everyone.ifEmpty { to } to cc
}

class ComposeViewModel(
    private val args: ComposeArgs,
    private val repository: MailRepository,
    private val drafts: DraftRepository,
    private val staging: AttachmentStaging,
    private val messenger: Messenger,
    private val clock: Clock,
    /** Outlives the screen, so the last keystrokes are still saved after leaving it. */
    private val appScope: CoroutineScope,
    /** Whether the mail server may be asked for people. */
    private val searchDirectory: suspend () -> Boolean = { false },
) : ViewModel() {
    private val _state = MutableStateFlow(ComposeState())
    val state: StateFlow<ComposeState> = _state.asStateFlow()
    private var saveJob: Job? = null
    private var suggestJob: Job? = null
    private var dirty = false

    /** Everyone the directory named while this message was written, to have them at once while typing goes on. */
    private val named = mutableMapOf<String, LinkedHashSet<Address>>()

    init {
        viewModelScope.launch {
            val accounts = repository.observeAccounts().first()
            val existing = drafts.get(args.id)
            var problem: String? = existing?.error
            val draft = existing ?: try {
                start(accounts) { problem = it }
            } catch (e: MailFailure) {
                problem = e.message
                Draft(id = args.id, accountId = accounts.firstOrNull()?.id.orEmpty(), mode = args.mode)
            }
            _state.update { it.copy(draft = draft, accounts = accounts, saved = existing != null, error = problem) }
        }
    }

    private suspend fun start(accounts: List<Account>, problem: (String) -> Unit): Draft {
        val source = args.messageId?.let { repository.message(it) }
        val account = accounts.firstOrNull { it.id == source?.summary?.accountId } ?: accounts.firstOrNull()
        val empty = Draft(id = args.id, accountId = account?.id.orEmpty(), mode = args.mode, sourceId = args.messageId)
        if (source == null) return empty
        return when (args.mode) {
            ComposeMode.REPLY, ComposeMode.REPLY_ALL -> {
                val (to, cc) = replyRecipients(source, account?.email.orEmpty(), args.mode == ComposeMode.REPLY_ALL)
                empty.copy(to = to, cc = cc, subject = prefixed("Re:", source.summary.subject), quote = quote(source))
            }
            ComposeMode.FORWARD -> empty.copy(
                subject = prefixed("Fwd:", source.summary.subject),
                quote = quote(source),
                attachments = source.attachments.mapNotNull { attachment ->
                    try {
                        val file = staging.newFile(attachment.name)
                        repository.saveAttachment(source.id, attachment.id, file)
                        DraftAttachment(file.name, file.length(), file.absolutePath)
                    } catch (e: MailFailure) {
                        problem("${attachment.name} could not be attached. ${e.message}")
                        null
                    }
                },
            )
            ComposeMode.NEW -> empty
        }
    }

    private fun quote(message: MailMessage) = Quote(
        author = message.summary.from.name.ifBlank { message.summary.from.email },
        time = fullTime(message.summary.sentAt, clock.zone),
        text = message.bodyText,
    )

    fun contact(email: String): Address = repository.contact(email) ?: Address(email, email)

    fun update(change: (Draft) -> Draft) {
        val current = _state.value
        if (current.sending || current.closed) return
        val before = current.draft ?: return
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

    /** Never cut off half way, so the draft and its engine copy stay in step. */
    private suspend fun persist(draft: Draft) = withContext(NonCancellable) {
        try {
            if (draft.isBlank) drafts.delete(draft.id) else drafts.save(draft)
            _state.update { if (it.draft == draft && !draft.isBlank) it.copy(saved = true) else it }
        } catch (e: MailFailure) {
            _state.update { it.copy(error = "The draft could not be saved. ${e.message}") }
        }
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
            suggest(field, text.trim())
        }
    }

    /** Looks up what was typed after a short pause; only the latest is answered. */
    private fun suggest(field: Field, typed: String) {
        if (typed.isEmpty()) return stopSuggesting(field)
        suggestJob?.cancel()
        // Those of another field must not be chosen for this one.
        _state.update { if (it.suggestions?.field == field) it else it.copy(suggestions = null) }
        suggestJob = viewModelScope.launch {
            delay(SUGGEST_DELAY_MS)
            val found = repository.suggest(typed)
            val account = _state.value.draft?.accountId.orEmpty()
            val known = named.getOrPut(account) { LinkedHashSet() }
            offer(field, typed, found, known.filter { it.matches(typed) })
            delay(DIRECTORY_DELAY_MS)
            if (!searchDirectory()) return@launch
            val fromServer = repository.searchDirectory(account, typed)
            if (fromServer.isEmpty()) return@launch
            known += fromServer
            offer(field, typed, found, fromServer)
        }
    }

    private fun offer(field: Field, typed: String, found: List<Address>, directory: List<Address>) {
        _state.update { state ->
            val draft = state.draft ?: return@update state
            val left = (draft.to + draft.cc + draft.bcc).map { it.lowercase() }.toMutableSet()
            fun List<Address>.fresh(most: Int) =
                filter { Validation.isEmail(it.email) }.filter { left.add(it.email.lowercase()) }.take(most)
            // Everyone found in the mail counts as known, also those there is no room for.
            val own = found.fresh(Int.MAX_VALUE).take(MAX_SUGGESTIONS)
            state.copy(suggestions = Suggestions(field, typed, own + directory.fresh(MAX_FROM_DIRECTORY)))
        }
    }

    /** The field was emptied, left or filled. */
    fun stopSuggesting(field: Field) {
        suggestJob?.cancel()
        _state.update { if (it.suggestions?.field == field) it.copy(suggestions = null) else it }
    }

    /** A suggestion was tapped: it takes the place of what was typed. */
    fun choose(field: Field, person: Address) = commit(field, person.email)

    fun commit(field: Field, text: String) {
        val address = text.trim()
        if (!Validation.isEmail(address)) return
        stopSuggesting(field)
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

    /** Copies in what the file picker returned. */
    fun attachFrom(uris: List<String>) {
        if (uris.isEmpty()) return
        _state.update { it.copy(attaching = true) }
        viewModelScope.launch {
            var problem: String? = null
            for (uri in uris) {
                try {
                    attach(staging.stage(uri))
                } catch (e: MailFailure) {
                    problem = e.message
                }
            }
            _state.update { it.copy(attaching = false, error = problem ?: it.error) }
        }
    }

    fun discard() {
        val draft = _state.value.draft ?: return
        dirty = false
        val pending = saveJob
        pending?.cancel()
        appScope.launch {
            pending?.join()
            try {
                drafts.delete(draft.id)
            } catch (e: MailFailure) {
                messenger.show(e.message)
                return@launch
            }
            if (draft.isBlank) return@launch
            messenger.show(
                UiMessage("Draft discarded", "Undo", millis = 6_000) {
                    appScope.reporting(messenger) { drafts.save(draft.copy(engineId = null)) }
                },
            )
        }
    }

    /**
     * Puts the message in the outbox; [ComposeState.closed] follows once it is there, and nothing is claimed before.
     * [reopen] is called with the draft id if the user takes the send back.
     */
    fun send(reopen: (String) -> Unit) {
        val state = _state.value
        if (state.sending || state.closed) return
        if (state.attaching) return fail("An attachment is still being added")
        var draft = state.draft ?: return
        for (field in Field.entries) {
            val pending = when (field) {
                Field.TO -> draft.toInput
                Field.CC -> draft.ccInput
                Field.BCC -> draft.bccInput
            }.trim()
            if (pending.isEmpty()) continue
            if (!Validation.isEmail(pending)) return fail("“$pending” is not an email address")
            commit(field, pending)
            draft = _state.value.draft ?: return
        }
        if (draft.to.isEmpty() && draft.cc.isEmpty() && draft.bcc.isEmpty()) return fail("Add at least one recipient")
        if (state.from == null) return fail("Choose the account to send from")
        if (draft.maybeSent) {
            _state.update { it.copy(confirmResend = true) }
            return
        }
        queue(draft, reopen)
    }

    /** The answer to "it may already have been sent". */
    fun confirmResend(yes: Boolean, reopen: (String) -> Unit) {
        _state.update { it.copy(confirmResend = false) }
        val draft = _state.value.draft ?: return
        if (yes) queue(draft.copy(maybeSent = false, error = null), reopen)
    }

    private fun fail(text: String) = _state.update { it.copy(error = text) }

    private fun queue(draft: Draft, reopen: (String) -> Unit) {
        dirty = false
        val pending = saveJob
        pending?.cancel()
        _state.update { it.copy(sending = true, error = null) }
        appScope.launch {
            pending?.join()
            try {
                val ticket = repository.queueSend(draft)
                _state.update { it.copy(sending = false, closed = true) }
                messenger.show(
                    UiMessage("Sending", "Undo", millis = SEND_UNDO_MILLIS - 200) {
                        appScope.reporting(messenger) {
                            if (repository.cancelSend(ticket)) {
                                reopen(ticket.draftId)
                            } else {
                                messenger.show("Too late: it has already been sent")
                            }
                        }
                    },
                )
            } catch (e: MailFailure) {
                dirty = true
                _state.update { it.copy(sending = false, error = e.message) }
            }
        }
    }
}
