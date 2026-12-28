package com.bemail.core.engine

import com.bemail.core.engine.ffi.AccountInfo
import com.bemail.core.engine.ffi.AccountSettings
import com.bemail.core.engine.ffi.AccountState
import com.bemail.core.engine.ffi.AddStep
import com.bemail.core.engine.ffi.Address as FfiAddress
import com.bemail.core.engine.ffi.ComposeKind
import com.bemail.core.engine.ffi.Draft as FfiDraft
import com.bemail.core.engine.ffi.Folder as FfiFolder
import com.bemail.core.engine.ffi.Message
import com.bemail.core.engine.ffi.MessageRow
import com.bemail.core.engine.ffi.Pop3Options
import com.bemail.core.engine.ffi.Problem as FfiProblem
import com.bemail.core.engine.ffi.SavedDraft
import com.bemail.core.engine.ffi.Security as FfiSecurity
import com.bemail.core.engine.ffi.Server
import com.bemail.core.engine.ffi.AccountKind as FfiAccountKind
import com.bemail.core.engine.ffi.FolderRole as FfiFolderRole
import com.bemail.core.model.Account
import com.bemail.core.model.AccountKind
import com.bemail.core.model.AccountSetup
import com.bemail.core.model.AccountStatus
import com.bemail.core.model.AddStage
import com.bemail.core.model.Address
import com.bemail.core.model.Attachment
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.Draft
import com.bemail.core.model.DraftAttachment
import com.bemail.core.model.Folder
import com.bemail.core.model.FolderRole
import com.bemail.core.model.MailMessage
import com.bemail.core.model.MailText
import com.bemail.core.model.MessageSummary
import com.bemail.core.model.Problem
import com.bemail.core.model.Security
import com.bemail.core.model.ServerSetup
import java.io.File
import java.time.Instant

internal fun FfiAccountKind.toModel() = when (this) {
    FfiAccountKind.GMAIL -> AccountKind.GMAIL
    FfiAccountKind.OUTLOOK -> AccountKind.OUTLOOK
    FfiAccountKind.IMAP -> AccountKind.IMAP
    FfiAccountKind.POP3 -> AccountKind.POP3
}

internal fun AccountKind.toFfi() = when (this) {
    AccountKind.GMAIL -> FfiAccountKind.GMAIL
    AccountKind.OUTLOOK -> FfiAccountKind.OUTLOOK
    AccountKind.IMAP -> FfiAccountKind.IMAP
    AccountKind.POP3 -> FfiAccountKind.POP3
}

internal fun FfiFolderRole.toModel() = when (this) {
    FfiFolderRole.INBOX -> FolderRole.INBOX
    FfiFolderRole.SENT -> FolderRole.SENT
    FfiFolderRole.DRAFTS -> FolderRole.DRAFTS
    FfiFolderRole.ARCHIVE -> FolderRole.ARCHIVE
    FfiFolderRole.SPAM -> FolderRole.SPAM
    FfiFolderRole.TRASH -> FolderRole.TRASH
    FfiFolderRole.CUSTOM -> FolderRole.CUSTOM
}

internal fun FolderRole.toFfi() = when (this) {
    FolderRole.INBOX -> FfiFolderRole.INBOX
    FolderRole.SENT -> FfiFolderRole.SENT
    FolderRole.DRAFTS -> FfiFolderRole.DRAFTS
    FolderRole.ARCHIVE -> FfiFolderRole.ARCHIVE
    FolderRole.SPAM -> FfiFolderRole.SPAM
    FolderRole.TRASH -> FfiFolderRole.TRASH
    FolderRole.CUSTOM -> FfiFolderRole.CUSTOM
}

internal fun AccountState.toModel(): AccountStatus = when (this) {
    is AccountState.New -> AccountStatus.New
    is AccountState.Syncing -> AccountStatus.Syncing(done.toInt(), total.toInt())
    is AccountState.UpToDate -> AccountStatus.UpToDate(Instant.ofEpochSecond(at))
    is AccountState.Offline -> AccountStatus.Offline(Instant.ofEpochSecond(since))
    is AccountState.Failed -> AccountStatus.Failed(
        when (problem) {
            FfiProblem.PASSWORD -> Problem.PASSWORD
            FfiProblem.CERTIFICATE -> Problem.CERTIFICATE
            FfiProblem.OTHER -> Problem.OTHER
        },
        text,
    )
}

internal fun AccountInfo.toModel() = Account(
    id = id.toString(),
    name = settings.name.ifBlank { settings.email },
    email = settings.email,
    kind = settings.kind.toModel(),
    status = state.toModel(),
    unread = unread.toInt(),
    inAllInboxes = settings.inAllInboxes,
)

internal fun FfiFolder.toModel() = Folder(id.toString(), account.toString(), name, role.toModel(), unread.toInt(), total.toInt())

internal fun FfiAddress.toModel() = if (name.isBlank()) Address(email, email) else Address(name, email)

internal fun MessageRow.toModel(folderId: String = "") = MessageSummary(
    id = id.toString(),
    accountId = account.toString(),
    folderId = folderId,
    conversationId = "",
    from = from.toModel(),
    subject = subject.ifBlank { "(no subject)" },
    preview = preview,
    sentAt = Instant.ofEpochSecond(date),
    unread = unread,
    starred = starred,
    hasAttachments = hasAttachments,
)

internal fun Message.toModel() = MailMessage(
    summary = row.toModel(folder.toString()),
    to = to.map { it.toModel() },
    cc = cc.map { it.toModel() },
    bodyText = text,
    bodyHtml = html,
    attachments = attachments.map { Attachment(it.id.toString(), it.name, it.size.toLong(), it.mimeType) },
    replyTo = replyTo.map { it.toModel() },
)

internal fun Security.toFfi() = if (this == Security.TLS) FfiSecurity.TLS else FfiSecurity.START_TLS

internal fun FfiSecurity.toModel() = if (this == FfiSecurity.TLS) Security.TLS else Security.STARTTLS

internal fun ServerSetup.toFfi() = Server(host.trim(), port.toUShort(), security.toFfi())

internal fun Server.toModel() = ServerSetup(host, port.toInt(), security.toModel())

internal fun AccountSetup.toFfi(checkMinutes: Int) = AccountSettings(
    name = name.ifBlank { email.substringAfter('@') }.trim(),
    displayName = displayName.trim(),
    email = email.trim(),
    username = username.trim().ifEmpty { email.trim() },
    kind = kind.toFfi(),
    incoming = incoming.toFfi(),
    outgoing = outgoing.toFfi(),
    pop3 = if (kind == AccountKind.POP3) {
        Pop3Options(leaveOnServer, if (leaveOnServer) deleteAfterDays?.toUInt() else null)
    } else {
        null
    },
    checkEveryMinutes = checkMinutes.coerceAtLeast(1).toUInt(),
    inAllInboxes = inAllInboxes,
)

internal fun AccountSettings.toSetup() = AccountSetup(
    email = email,
    kind = kind.toModel(),
    incoming = incoming.toModel(),
    outgoing = outgoing.toModel(),
    name = name,
    displayName = displayName,
    username = username,
    leaveOnServer = pop3?.leaveOnServer ?: true,
    deleteAfterDays = pop3?.deleteAfterDays?.toInt(),
    inAllInboxes = inAllInboxes,
)

internal fun AddStep.toModel() = when (this) {
    AddStep.INCOMING -> AddStage.INCOMING
    AddStep.OUTGOING -> AddStage.OUTGOING
    AddStep.SAVING -> AddStage.SAVING
}

private fun ComposeMode.toFfi() = when (this) {
    ComposeMode.NEW -> ComposeKind.NEW
    ComposeMode.REPLY -> ComposeKind.REPLY
    ComposeMode.REPLY_ALL -> ComposeKind.REPLY_ALL
    ComposeMode.FORWARD -> ComposeKind.FORWARD
}

private fun ComposeKind.toModel() = when (this) {
    ComposeKind.NEW -> ComposeMode.NEW
    ComposeKind.REPLY -> ComposeMode.REPLY
    ComposeKind.REPLY_ALL -> ComposeMode.REPLY_ALL
    ComposeKind.FORWARD -> ComposeMode.FORWARD
}

internal fun Draft.toFfi(id: Long?): FfiDraft {
    fun addresses(list: List<String>) = list.map { FfiAddress("", it) }
    return FfiDraft(
        id = id,
        account = accountId.toLong(),
        kind = mode.toFfi(),
        source = sourceId?.toLongOrNull(),
        to = addresses(to),
        cc = addresses(cc),
        bcc = addresses(bcc),
        subject = subject,
        text = MailText.plain(this),
        html = MailText.html(this),
        attachments = attachments.map { it.uri },
    )
}

/** A draft only the engine knows, such as one whose formatting record was lost. */
internal fun SavedDraft.toModel(key: String): Draft = Draft(
    id = key,
    accountId = draft.account.toString(),
    to = draft.to.map { it.email },
    cc = draft.cc.map { it.email },
    bcc = draft.bcc.map { it.email },
    subject = draft.subject,
    body = draft.text,
    attachments = draft.attachments.map { File(it).let { file -> DraftAttachment(file.name, file.length(), it) } },
    mode = draft.kind.toModel(),
    sourceId = draft.source?.toString(),
    engineId = draft.id,
    error = error,
    maybeSent = maybeSent,
)
