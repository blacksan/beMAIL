package com.bemail.feature.message

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContract
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.runtime.remember
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.FloatingPill
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.Attachment
import com.bemail.core.model.MailMessage
import com.bemail.core.ui.Avatar
import com.bemail.core.ui.MessageRow
import com.bemail.core.ui.fileSize

private val webAddress = Regex("https?://[^\\s<>\"]+", RegexOption.IGNORE_CASE)

/** [text] with its web addresses made links, without the punctuation of the sentence around them. */
internal fun withLinks(text: String, colour: Color): AnnotatedString = buildAnnotatedString {
    append(text)
    webAddress.findAll(text).forEach { found ->
        var url = found.value.trimEnd('.', ',', ';', ':', '!', '?', '\'', '*', '_', ']', '}')
        if (url.endsWith(')') && '(' !in url) url = url.trimEnd(')')
        val style = SpanStyle(color = colour, textDecoration = TextDecoration.Underline)
        addLink(LinkAnnotation.Url(url, TextLinkStyles(style)), found.range.first, found.range.first + url.length)
    }
}

/** The colours of the card a message lies on. */
@Composable
fun mailColours(): MailColours {
    val scheme = MaterialTheme.colorScheme
    fun Color.rgb() = toArgb() and 0xFFFFFF
    return MailColours(
        dark = AppTheme.isDark,
        background = scheme.surfaceContainerLow.rgb(),
        text = scheme.onSurface.rgb(),
        muted = scheme.onSurfaceVariant.rgb(),
        link = scheme.primary.rgb(),
    )
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MessageScreen(
    viewModel: MessageViewModel,
    onBack: () -> Unit,
    onReply: (String) -> Unit,
    onReplyAll: (String) -> Unit,
    onForward: (String) -> Unit,
    onOpenMessage: (String) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    var more by rememberSaveable { mutableStateOf(false) }
    var saving by rememberSaveable { mutableStateOf<String?>(null) }
    val message = state.message
    val colours = mailColours()
    LaunchedEffect(colours) { viewModel.recolour(colours) }
    val save = rememberLauncherForActivityResult(CreateAnyDocument()) { uri ->
        val attachment = state.message?.attachments?.firstOrNull { it.id == saving }
        saving = null
        if (uri != null && attachment != null) viewModel.save(attachment, uri.toString())
    }

    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = 86.dp,
            topBar = {
                PillTopBar(
                    title = message?.summary?.subject.orEmpty(),
                    subtitle = state.place,
                    navigation = { PillIconButton(LineIcons.Back, "Back", onBack) },
                    action = { if (message != null) PillIconButton(BeIcons.Archive, "Archive", { viewModel.archive(); onBack() }) },
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
                if (message == null) {
                    item(key = "status") { Unavailable(state, viewModel::load) }
                    return@LazyColumn
                }
                item(key = "body") {
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                            Header(state, viewModel::toggleStar)
                            val html = state.html
                            if (html != null) {
                                if (html.blockedRemote && !state.showPictures) {
                                    Row(verticalAlignment = Alignment.CenterVertically) {
                                        Text(
                                            "Pictures from the internet are not loaded",
                                            Modifier.weight(1f),
                                            style = MaterialTheme.typography.bodySmall,
                                            color = MaterialTheme.colorScheme.onSurfaceVariant,
                                        )
                                        TextButton(onClick = viewModel::showPictures) { Text("Show") }
                                    }
                                }
                                HtmlBody(html, allowRemote = state.showPictures)
                            } else {
                                val linkColour = MaterialTheme.colorScheme.primary
                                SelectionContainer {
                                    Text(remember(message.bodyText, linkColour) { withLinks(message.bodyText, linkColour) }, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurface)
                                }
                            }
                        }
                    }
                }
                if (message.attachments.isNotEmpty()) {
                    item(key = "attachments") {
                        Attachments(
                            message.attachments,
                            busy = state.busy,
                            onOpen = viewModel::open,
                            onSave = { saving = it.id; save.launch(it.name to it.mimeType) },
                        )
                    }
                }
                if (state.earlier.isNotEmpty()) {
                    item(key = "earlier") {
                        SectionLabel("Earlier in this conversation")
                        AppCard(Modifier.padding(horizontal = 16.dp)) {
                            state.earlier.forEachIndexed { i, row ->
                                if (i > 0) RowDivider()
                                MessageRow(row, onClick = { onOpenMessage(row.id) })
                            }
                        }
                    }
                }
            }
        }
        if (message != null) {
            FloatingPill(
                Modifier
                    .align(Alignment.BottomCenter)
                    .navigationBarsPadding()
                    .padding(start = 12.dp, end = 12.dp, bottom = 18.dp),
            ) {
                // Everyone, unless the sender is the only one: that choice is among the other actions.
                PillButton(
                    if (state.canReplyAll) "Reply all" else "Reply",
                    { if (state.canReplyAll) onReplyAll(message.id) else onReply(message.id) },
                    Modifier.weight(1f), BeIcons.Reply, height = 52.dp,
                )
                PillIconButton(BeIcons.Forward, "Forward", { onForward(message.id) })
                PillIconButton(BeIcons.Folder, "More actions", { more = true })
                PillIconButton(
                    BeIcons.Trash,
                    "Delete",
                    { if (viewModel.delete()) onBack() },
                    tint = MaterialTheme.colorScheme.error,
                )
            }
        }
    }

    if (state.confirmDelete) {
        AlertDialog(
            onDismissRequest = { viewModel.confirmDelete(false) },
            title = { Text("Delete for good?") },
            text = { Text("It is removed from this phone and from the server. This cannot be undone.") },
            confirmButton = { TextButton(onClick = { if (viewModel.confirmDelete(true)) onBack() }) { Text("Delete") } },
            dismissButton = { TextButton(onClick = { viewModel.confirmDelete(false) }) { Text("Cancel") } },
        )
    }

    if (more && message != null) {
        ModalBottomSheet(onDismissRequest = { more = false }) {
            Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
                fun done(leave: Boolean, work: () -> Unit) {
                    more = false
                    work()
                    if (leave) onBack()
                }
                val primary = MaterialTheme.colorScheme.primary
                if (state.canReplyAll) {
                    CardRow(
                        "Reply to sender only",
                        message.replyTo.ifEmpty { listOf(message.summary.from) }.joinToString { it.name.ifBlank { it.email } },
                        onClick = { done(false) { onReply(message.id) } },
                        leading = { TintedIcon(BeIcons.Reply, primary) },
                    )
                }
                if (state.html != null && colours.dark) {
                    CardRow(
                        if (state.originalColours) "Dark colours" else "Original colours",
                        "",
                        onClick = { done(false) { viewModel.toggleOriginalColours() } },
                        leading = { TintedIcon(BeIcons.Options, primary) },
                    )
                }
                CardRow("Mark as unread", "", onClick = { done(true) { viewModel.markUnread() } }, leading = { TintedIcon(BeIcons.Inbox, primary) })
                CardRow(
                    if (state.inSpam) "Not spam" else "Mark as spam",
                    "",
                    onClick = { done(true) { viewModel.spam(state.inSpam) } },
                    leading = { TintedIcon(BeIcons.Spam, primary) },
                )
                SectionLabel("Move to")
                state.folders.forEach { folder ->
                    CardRow(
                        title = folder.name,
                        subtitle = "",
                        onClick = { done(true) { viewModel.moveTo(folder) } },
                        leading = { TintedIcon(BeIcons.Folder, primary) },
                    )
                }
            }
        }
    }
}

/** Asks where to save, offering the attachment's own name and type. */
private class CreateAnyDocument : ActivityResultContract<Pair<String, String>, Uri?>() {
    override fun createIntent(context: Context, input: Pair<String, String>): Intent =
        Intent(Intent.ACTION_CREATE_DOCUMENT)
            .addCategory(Intent.CATEGORY_OPENABLE)
            .setType(input.second.ifBlank { "application/octet-stream" })
            .putExtra(Intent.EXTRA_TITLE, input.first)

    override fun parseResult(resultCode: Int, intent: Intent?): Uri? =
        intent?.data?.takeIf { resultCode == Activity.RESULT_OK }
}

@Composable
private fun Unavailable(state: MessageState, onRetry: () -> Unit) {
    val failure = state.failure
    when {
        state.loading -> Box(Modifier.fillMaxWidth().padding(32.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        failure != null -> Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
            EmptyState(BeIcons.Cloud, "Could not open the message", failure)
            PillButton("Try again", onRetry)
        }
        else -> EmptyState(BeIcons.Inbox, "Message gone", "It was moved or deleted.")
    }
}

@Composable
private fun Header(state: MessageState, onStar: () -> Unit) {
    val message = state.message ?: return
    val scheme = MaterialTheme.colorScheme
    var open by rememberSaveable(message.id) { mutableStateOf(false) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        val from = message.summary.from
        Row(
            Modifier
                .weight(1f)
                .clip(MaterialTheme.shapes.medium)
                .clickable(onClickLabel = if (open) "Hide who it went to" else "Show who it went to", role = Role.Button) { open = !open },
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Avatar(from, size = 48.dp)
            Column(Modifier.weight(1f)) {
                Text(from.name.ifBlank { from.email }, style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
                if (from.name.isNotBlank() && !from.email.equals(from.name, ignoreCase = true)) {
                    Text(from.email, style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
                }
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        "${state.recipients} · ${state.time}",
                        Modifier.weight(1f, fill = false),
                        style = MaterialTheme.typography.bodySmall,
                        color = scheme.onSurfaceVariant,
                    )
                    Icon(
                        LineIcons.Down, null,
                        Modifier.padding(start = 2.dp).size(18.dp).rotate(if (open) 180f else 0f),
                        tint = scheme.onSurfaceVariant,
                    )
                }
            }
        }
        val starred = message.summary.starred
        PillIconButton(
            if (starred) LineIcons.StarFilled else BeIcons.Star,
            if (starred) "Remove star" else "Star",
            onStar,
            container = Color.Transparent,
            tint = if (starred) scheme.secondary else scheme.onSurfaceVariant,
            size = 48.dp,
        )
    }
    if (open) Details(message, state.fullTime)
}

/** Everyone the message names, to be read and copied. */
@Composable
private fun Details(message: MailMessage, sent: String) {
    val scheme = MaterialTheme.colorScheme
    val from = listOf(message.summary.from)
    val people = listOf(
        "From" to from,
        "To" to message.to,
        "Cc" to message.cc,
        "Reply to" to message.replyTo.filter { reply -> from.none { it.email.equals(reply.email, ignoreCase = true) } },
    ).filter { it.second.isNotEmpty() }
    SelectionContainer {
        Column(
            Modifier.fillMaxWidth().clip(MaterialTheme.shapes.medium).background(scheme.surfaceContainerHigh).padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            people.forEach { (label, all) ->
                Detail(label) {
                    all.forEach { person ->
                        Column {
                            val named = person.name.isNotBlank() && !person.name.equals(person.email, ignoreCase = true)
                            if (named) Text(person.name, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface)
                            Text(
                                person.email,
                                style = if (named) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium,
                                color = if (named) scheme.onSurfaceVariant else scheme.onSurface,
                            )
                        }
                    }
                }
            }
            Detail("Sent") { Text(sent, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface) }
        }
    }
}

@Composable
private fun Detail(label: String, content: @Composable () -> Unit) {
    Row {
        Text(
            label, Modifier.width(72.dp),
            style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(8.dp)) { content() }
    }
}

@Composable
private fun Attachments(
    attachments: List<Attachment>,
    busy: String?,
    onOpen: (Attachment) -> Unit,
    onSave: (Attachment) -> Unit,
) {
    val total = fileSize(attachments.sumOf { it.sizeBytes })
    val noun = if (attachments.size == 1) "attachment" else "attachments"
    SectionLabel("${attachments.size} $noun · $total")
    AppCard(Modifier.padding(horizontal = 16.dp)) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            attachments.forEach { file ->
                Row(
                    Modifier.clickable(onClickLabel = "Open") { onOpen(file) },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    TintedIcon(BeIcons.Options, MaterialTheme.colorScheme.primary)
                    Column(Modifier.weight(1f)) {
                        Text(file.name, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                        Text(fileSize(file.sizeBytes), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    if (busy == file.id) {
                        CircularProgressIndicator(Modifier.size(24.dp))
                    } else {
                        PillIconButton(
                            BeIcons.Downloads,
                            "Save ${file.name}",
                            { onSave(file) },
                            container = MaterialTheme.colorScheme.primary.copy(alpha = 0.14f),
                            tint = MaterialTheme.colorScheme.primary,
                            size = 48.dp,
                            iconSize = 20.dp,
                        )
                    }
                }
            }
        }
    }
}
