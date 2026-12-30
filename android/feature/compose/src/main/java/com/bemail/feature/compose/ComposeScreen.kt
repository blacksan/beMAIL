package com.bemail.feature.compose

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.relocation.BringIntoViewRequester
import androidx.compose.foundation.relocation.bringIntoViewRequester
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.minimumInteractiveComponentSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextRange
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.OffsetMapping
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.text.input.TransformedText
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.FloatingPill
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.Address
import com.bemail.core.model.ComposeMode
import com.bemail.core.model.Draft
import com.bemail.core.model.StyleSpan
import com.bemail.core.model.TextStyleKind
import com.bemail.core.ui.Avatar
import com.bemail.core.ui.fileSize
import java.text.Normalizer
import kotlinx.coroutines.Dispatchers

private fun styled(spans: List<StyleSpan>) = VisualTransformation { text ->
    val out = AnnotatedString.Builder(text)
    spans.forEach {
        val start = it.start.coerceIn(0, text.length)
        val end = it.end.coerceIn(start, text.length)
        val style = when (it.style) {
            TextStyleKind.BOLD -> SpanStyle(fontWeight = FontWeight.Bold)
            TextStyleKind.ITALIC -> SpanStyle(fontStyle = FontStyle.Italic)
            TextStyleKind.UNDERLINE -> SpanStyle(textDecoration = TextDecoration.Underline)
        }
        out.addStyle(style, start, end)
    }
    TransformedText(out.toAnnotatedString(), OffsetMapping.Identity)
}

@Composable
fun ComposeScreen(
    viewModel: ComposeViewModel,
    mode: ComposeMode,
    onClose: () -> Unit,
    onUndoSend: (String) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle(context = Dispatchers.Main.immediate)
    val draft = state.draft
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { viewModel.flush() }

    var body by remember { mutableStateOf(TextFieldValue()) }
    // The field is the source of truth once loaded; feeding the flow back would move the cursor while typing.
    var loaded by remember { mutableStateOf(false) }
    if (draft != null && !loaded) {
        body = TextFieldValue(draft.body, TextRange(draft.body.length))
        loaded = true
    }

    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenMultipleDocuments()) { uris ->
        viewModel.attachFrom(uris.map { it.toString() })
    }
    LaunchedEffect(state.closed) { if (state.closed) onClose() }
    if (state.confirmResend) {
        AlertDialog(
            onDismissRequest = { viewModel.confirmResend(false, onUndoSend) },
            title = { Text("Send again?") },
            text = { Text("The last try ended before the server answered, so it may already have been delivered. Check your Sent folder first.") },
            confirmButton = { TextButton(onClick = { viewModel.confirmResend(true, onUndoSend) }) { Text("Send again") } },
            dismissButton = { TextButton(onClick = { viewModel.confirmResend(false, onUndoSend) }) { Text("Not now") } },
        )
    }

    fun onEdit(edit: RichText.Edit) {
        body = TextFieldValue(edit.text, TextRange(edit.start, edit.end))
        viewModel.update { it.copy(body = edit.text, spans = edit.spans) }
    }

    fun list(numbered: Boolean) =
        onEdit(RichText.toggleList(body.text, draft?.spans.orEmpty(), body.selection.min, body.selection.max, numbered))

    fun onBody(value: TextFieldValue) {
        val old = body.text
        // One new line was typed, not text pasted or taken away.
        if (value.selection.collapsed && value.text.count { it == '\n' } == old.count { it == '\n' } + 1) {
            val spans = RichText.adjust(old, value.text, viewModel.state.value.draft?.spans.orEmpty())
            RichText.continueList(value.text, spans, value.selection.start)?.let {
                onEdit(it)
                return
            }
        }
        body = value
        if (value.text != old) viewModel.update { it.copy(body = value.text, spans = RichText.adjust(old, value.text, it.spans)) }
    }

    var hint by remember { mutableStateOf<String?>(null) }
    fun format(style: TextStyleKind) {
        val selection = body.selection
        if (selection.collapsed) {
            hint = "Select some text first, then choose a style"
        } else {
            hint = null
            viewModel.update { it.copy(spans = RichText.toggle(it.spans, selection.min, selection.max, style)) }
        }
    }

    val title = when (draft?.mode ?: mode) {
        ComposeMode.REPLY -> "Reply"
        ComposeMode.REPLY_ALL -> "Reply all"
        ComposeMode.FORWARD -> "Forward"
        ComposeMode.NEW -> "New message"
    }

    Column(Modifier.fillMaxSize().background(MaterialTheme.colorScheme.background).imePadding()) {
        PillTopBar(
            title = title,
            subtitle = when {
                state.sending -> "Putting it in the outbox"
                state.attaching -> "Adding the file"
                state.saved -> "Draft saved"
                else -> null
            },
            navigation = { PillIconButton(LineIcons.Close, "Close and keep draft", { viewModel.flush(); onClose() }) },
            action = {
                PillIconButton(
                    BeIcons.Send,
                    "Send",
                    { viewModel.send(onUndoSend) },
                    container = MaterialTheme.colorScheme.primary,
                    tint = MaterialTheme.colorScheme.onPrimary,
                    iconSize = 26.dp,
                )
            },
        )
        BoxWithConstraints(Modifier.weight(1f)) {
            val viewport = maxHeight
            Column(
                Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 16.dp, end = 16.dp, top = 6.dp, bottom = 12.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                if (draft != null) {
                    Fields(viewModel, state, draft)
                    (state.error ?: hint)?.let {
                        Text(
                            it,
                            Modifier.padding(horizontal = 4.dp),
                            style = MaterialTheme.typography.bodySmall,
                            color = if (state.error != null) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                        )
                    }
                    AppCard(Modifier.heightIn(min = (viewport - 200.dp).coerceAtLeast(220.dp))) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                            val style = MaterialTheme.typography.bodyLarge.copy(color = MaterialTheme.colorScheme.onSurface)
                            Box {
                                if (body.text.isEmpty()) {
                                    Text("Write your message", style = style.copy(color = MaterialTheme.colorScheme.onSurfaceVariant))
                                }
                                BasicTextField(
                                    value = body,
                                    onValueChange = ::onBody,
                                    textStyle = style,
                                    cursorBrush = SolidColor(MaterialTheme.colorScheme.primary),
                                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences),
                                    visualTransformation = styled(draft.spans),
                                    modifier = Modifier.fillMaxWidth().heightIn(min = 96.dp).semantics { contentDescription = "Message" },
                                )
                            }
                            draft.quote?.let { QuoteBlock(it.author, it.time, it.text) }
                            draft.attachments.forEach { file ->
                                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                                    Icon(BeIcons.Options, null, tint = MaterialTheme.colorScheme.primary)
                                    Column(Modifier.weight(1f)) {
                                        Text(file.name, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                                        Text(fileSize(file.sizeBytes), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                                    }
                                    PillIconButton(
                                        LineIcons.Close,
                                        "Remove ${file.name}",
                                        { viewModel.update { it.copy(attachments = it.attachments - file) } },
                                        container = AppTheme.extended.tonal,
                                        size = 48.dp,
                                        iconSize = 20.dp,
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
        // While choosing a recipient the tools make way, so that more fits above the keyboard.
        if (state.suggestions?.people.isNullOrEmpty()) FloatingPill(Modifier.navigationBarsPadding().padding(start = 12.dp, end = 12.dp, bottom = 12.dp)) {
            Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                ToolButton("Attach a file", { picker.launch(arrayOf("*/*")) }, MaterialTheme.colorScheme.background) {
                    Icon(BeIcons.Clip, null, tint = MaterialTheme.colorScheme.onSurface)
                }
                ToolButton("Bold", { format(TextStyleKind.BOLD) }) { Letter("B", TextStyle(fontWeight = FontWeight.ExtraBold)) }
                ToolButton("Italic", { format(TextStyleKind.ITALIC) }) { Letter("I", TextStyle(fontStyle = FontStyle.Italic)) }
                ToolButton("Underline", { format(TextStyleKind.UNDERLINE) }) { Letter("U", TextStyle(textDecoration = TextDecoration.Underline)) }
                ToolButton("Bulleted list", { list(numbered = false) }) {
                    Icon(LineIcons.BulletList, null, tint = MaterialTheme.colorScheme.onSurface)
                }
                ToolButton("Numbered list", { list(numbered = true) }) {
                    Icon(LineIcons.NumberedList, null, tint = MaterialTheme.colorScheme.onSurface)
                }
                ToolButton("Discard draft", { viewModel.discard(); onClose() }) {
                    Icon(BeIcons.Trash, null, tint = MaterialTheme.colorScheme.error)
                }
            }
        } else {
            Spacer(Modifier.navigationBarsPadding())
        }
    }
}

/** 48 dp wide, or a little less where seven do not fit: at 360 dp. */
@Composable
private fun RowScope.ToolButton(label: String, onClick: () -> Unit, container: Color = Color.Transparent, content: @Composable () -> Unit) {
    Box(
        Modifier
            .weight(1f, fill = false)
            .size(48.dp)
            .clip(CircleShape)
            .background(container)
            .clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) { content() }
}

@Composable
private fun Letter(letter: String, style: TextStyle) {
    Text(letter, style = MaterialTheme.typography.titleLarge.merge(style), color = MaterialTheme.colorScheme.onSurface)
}

/** The email being answered: two lines of it, or all of it once tapped. */
@Composable
private fun QuoteBlock(author: String, time: String, text: String) {
    var open by rememberSaveable { mutableStateOf(false) }
    val scheme = MaterialTheme.colorScheme
    Column(
        Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(AppTheme.extended.tonal)
            .clickable(onClickLabel = if (open) "Show less" else "Show the whole email", role = Role.Button) { open = !open }
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(if (open) 8.dp else 0.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                "$author, $time", Modifier.weight(1f),
                style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold), color = scheme.onSurface,
            )
            Icon(LineIcons.Down, null, Modifier.size(20.dp).rotate(if (open) 180f else 0f), tint = scheme.onSurfaceVariant)
        }
        if (open) {
            SelectionContainer { Text(text.trim(), style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface) }
        } else {
            Text(
                text.removePrefix("Hi,").trim().replace(Regex("\\s+"), " "),
                style = MaterialTheme.typography.bodySmall,
                color = scheme.onSurfaceVariant,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun FieldRow(label: String, trailing: (@Composable () -> Unit)? = null, content: @Composable () -> Unit) {
    Row(
        Modifier.fillMaxWidth().heightIn(min = 52.dp).padding(horizontal = 16.dp, vertical = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(label, Modifier.widthIn(min = 52.dp), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
        Box(Modifier.weight(1f)) { content() }
        trailing?.invoke()
    }
}

@Composable
private fun Fields(viewModel: ComposeViewModel, state: ComposeState, draft: Draft) {
    var choosing by remember { mutableStateOf(false) }
    var more by rememberSaveable { mutableStateOf(draft.cc.isNotEmpty() || draft.bcc.isNotEmpty()) }
    val scheme = MaterialTheme.colorScheme
    AppCard {
        Column(Modifier.padding(vertical = 4.dp)) {
            Box(Modifier.clickable(onClickLabel = "Choose the sending account") { choosing = true }) {
                FieldRow("From", trailing = { Icon(LineIcons.Down, null, Modifier.size(20.dp), tint = scheme.onSurfaceVariant) }) {
                    Text(state.from?.email.orEmpty(), style = MaterialTheme.typography.bodyLarge, color = scheme.onSurface, maxLines = 1, overflow = TextOverflow.MiddleEllipsis)
                }
                DropdownMenu(expanded = choosing, onDismissRequest = { choosing = false }) {
                    state.accounts.forEach { account ->
                        DropdownMenuItem(
                            text = { Text("${account.name} · ${account.email}") },
                            onClick = {
                                choosing = false
                                viewModel.update { it.copy(accountId = account.id) }
                            },
                        )
                    }
                }
            }
            RowDivider()
            Recipients(viewModel, state.suggestions, Field.TO, "To", draft.to, draft.toInput) {
                Text(
                    "Cc Bcc",
                    Modifier.minimumInteractiveComponentSize().clickable(role = Role.Button) { more = !more },
                    style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                    color = scheme.primary,
                )
            }
            if (more) {
                RowDivider()
                Recipients(viewModel, state.suggestions, Field.CC, "Cc", draft.cc, draft.ccInput)
                RowDivider()
                Recipients(viewModel, state.suggestions, Field.BCC, "Bcc", draft.bcc, draft.bccInput)
            }
            RowDivider()
            FieldRow("Subject") {
                BasicTextField(
                    value = draft.subject,
                    onValueChange = { text -> viewModel.update { it.copy(subject = text.replace("\n", " ")) } },
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = scheme.onSurface, fontWeight = FontWeight.SemiBold),
                    cursorBrush = SolidColor(scheme.primary),
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Sentences, imeAction = ImeAction.Next),
                    modifier = Modifier.fillMaxWidth().padding(vertical = 8.dp).semantics { contentDescription = "Subject" },
                )
            }
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Recipients(
    viewModel: ComposeViewModel,
    offered: Suggestions?,
    field: Field,
    label: String,
    chips: List<String>,
    input: String,
    trailing: (@Composable () -> Unit)? = null,
) {
    val scheme = MaterialTheme.colorScheme
    val suggestions = offered?.takeIf { it.field == field && it.people.isNotEmpty() }
    val intoView = remember { BringIntoViewRequester() }
    // The field and its suggestions move up above the keyboard; if both cannot fit, the field goes to the top.
    LaunchedEffect(suggestions?.people?.size) {
        if (suggestions != null) {
            withFrameNanos {}
            intoView.bringIntoView()
        }
    }
    Column(Modifier.bringIntoViewRequester(intoView)) {
        FieldRow(label, trailing) {
            FlowRow(
                Modifier.padding(vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalArrangement = Arrangement.spacedBy(2.dp),
                itemVerticalAlignment = Alignment.CenterVertically,
            ) {
                chips.forEach { email ->
                    val contact = viewModel.contact(email)
                    val name = contact.name
                    Row(
                        Modifier
                            .heightIn(min = 34.dp)
                            .clip(CircleShape)
                            .background(AppTheme.extended.tonal)
                            .clickable(onClickLabel = "Remove") { viewModel.remove(field, email) }
                            .padding(start = 4.dp, end = 12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Avatar(contact, size = 26.dp)
                        Text(name, style = MaterialTheme.typography.bodyMedium, color = scheme.onSurface, maxLines = 1, overflow = TextOverflow.Ellipsis)
                    }
                }
                BasicTextField(
                    value = input,
                    onValueChange = { viewModel.type(field, it) },
                    singleLine = true,
                    textStyle = MaterialTheme.typography.bodyLarge.copy(color = scheme.onSurface),
                    cursorBrush = SolidColor(scheme.primary),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { viewModel.commit(field, input) }),
                    // Takes the rest of the last line, and only starts a new one when little is left.
                    modifier = Modifier
                        .weight(1f)
                        .widthIn(min = 72.dp)
                        // Beside or under chips the line is kept as low as they are.
                        .padding(vertical = if (chips.isEmpty()) 8.dp else 2.dp)
                        .onFocusChanged {
                            if (!it.isFocused) {
                                viewModel.commit(field, input)
                                viewModel.stopSuggesting(field)
                            }
                        }
                        .semantics { contentDescription = "$label recipients" },
                )
            }
        }
        if (suggestions != null) SuggestionList(suggestions) { viewModel.choose(field, it) }
    }
}

@Composable
private fun SuggestionList(suggestions: Suggestions, onChoose: (Address) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().background(scheme.primary.copy(alpha = 0.07f)).padding(vertical = 4.dp).testTag("suggestions")) {
        suggestions.people.forEach { person ->
            Row(
                Modifier
                    .fillMaxWidth()
                    .heightIn(min = 56.dp)
                    .clickable(onClickLabel = "Add recipient", role = Role.Button) { onChoose(person) }
                    .padding(horizontal = 16.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Avatar(person, size = 40.dp)
                val named = !person.name.equals(person.email, ignoreCase = true)
                Column(Modifier.weight(1f)) {
                    if (named) {
                        Text(
                            emphasised(person.name, suggestions.typed, scheme.primary),
                            style = MaterialTheme.typography.titleSmall,
                            color = scheme.onSurface,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Text(
                        emphasised(person.email, suggestions.typed, scheme.primary),
                        style = if (named) MaterialTheme.typography.bodySmall else MaterialTheme.typography.bodyMedium,
                        color = if (named) scheme.onSurfaceVariant else scheme.onSurface,
                        maxLines = 1,
                        overflow = TextOverflow.MiddleEllipsis,
                    )
                }
            }
        }
    }
}

/** A letter without its accents and case, as the engine compares. */
private fun plain(text: String) = Normalizer.normalize(text, Normalizer.Form.NFD).replace(Regex("\\p{M}"), "").lowercase()

/** [text] with [typed] marked where a word of it starts so. */
private fun emphasised(text: String, typed: String, color: Color): AnnotatedString {
    val wanted = plain(typed)
    val start = text.indices.firstOrNull { (it == 0 || !text[it - 1].isLetterOrDigit()) && plain(text.substring(it)).startsWith(wanted) }
        ?: return AnnotatedString(text)
    var end = start
    while (end < text.length && plain(text.substring(start, end)).length < wanted.length) end++
    return buildAnnotatedString {
        append(text)
        addStyle(SpanStyle(color = color, fontWeight = FontWeight.Bold), start, end)
    }
}
