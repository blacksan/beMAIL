package com.bemail.feature.calendar

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.LinkAnnotation
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextLinkStyles
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.withLink
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.HidingTopBarScaffold
import com.bemail.core.designsystem.component.PillButton
import com.bemail.core.designsystem.component.PillIconButton
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.RowDivider
import com.bemail.core.designsystem.component.SectionLabel
import com.bemail.core.designsystem.component.Tag
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.model.Address
import com.bemail.core.model.Answer
import com.bemail.core.model.EditScope
import com.bemail.core.model.EventDetail
import com.bemail.core.ui.Avatar

private val LINK = Regex("""https://[^\s<>"'()\[\]]+""")

/** The notes, with their https addresses (and only those) tappable. */
internal fun linked(text: String, colour: Color): AnnotatedString = buildAnnotatedString {
    var from = 0
    val style = TextLinkStyles(SpanStyle(color = colour, textDecoration = TextDecoration.Underline))
    for (match in LINK.findAll(text)) {
        val url = match.value.trimEnd('.', ',', ';', ':', '!', '?')
        append(text.substring(from, match.range.first))
        withLink(LinkAnnotation.Url(url, style)) { append(url) }
        from = match.range.first + url.length
    }
    append(text.substring(from))
}

@Composable
fun EventScreen(viewModel: EventViewModel, onBack: () -> Unit, onEdit: (EditScope) -> Unit) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    LaunchedEffect(state.gone) { if (state.gone) onBack() }
    var deleting by rememberSaveable { mutableStateOf(false) }
    var choosingEdit by rememberSaveable { mutableStateOf(false) }
    val listState = rememberLazyListState()
    val detail = state.detail

    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = if (detail?.editable == true) 76.dp else 0.dp,
            topBar = {
                PillTopBar(
                    "Event",
                    navigation = { PillIconButton(LineIcons.Back, "Back", onBack) },
                    action = {
                        if (detail?.deletable == true) PillIconButton(BeIcons.Trash, "Delete", { deleting = true }, iconSize = 26.dp)
                    },
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
                if (detail != null) {
                    item(key = "title") { TitleCard(detail, state) }
                    item(key = "facts") { Facts(detail, state) }
                    if (detail.draft.notes.isNotBlank()) item(key = "notes") { Notes(detail.draft.notes) }
                    if (detail.attendees.isNotEmpty() || detail.organiser != null) item(key = "people") { People(detail) }
                    if (!detail.editable && detail.readOnlyReason.isNotEmpty()) {
                        item(key = "readonly") {
                            Text(
                                detail.readOnlyReason,
                                Modifier.padding(horizontal = 24.dp, vertical = 16.dp),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                            )
                        }
                    }
                }
            }
        }
        if (detail?.editable == true) {
            PillButton(
                "Edit",
                { if (detail.row.repeating) choosingEdit = true else onEdit(EditScope.ALL) },
                Modifier.align(Alignment.BottomCenter).navigationBarsPadding().fillMaxWidth().padding(16.dp),
                icon = BeIcons.Compose,
            )
        }
    }

    if (choosingEdit) {
        ScopeDialog(
            "Change a repeating event", "",
            onDismiss = { choosingEdit = false },
            onChosen = {
                choosingEdit = false
                onEdit(it)
            },
        )
    }
    if (deleting && detail != null) {
        val tells = when {
            detail.notifiesOthers -> "The people invited get an email."
            detail.invitation -> "It is taken off this calendar, and the organiser may be told that you declined."
            else -> ""
        }
        // An invitation can only be taken off as a whole.
        if (detail.row.repeating && !detail.invitation) {
            ScopeDialog(
                "Delete a repeating event", tells,
                onDismiss = { deleting = false },
                onChosen = {
                    deleting = false
                    viewModel.delete(it)
                },
            )
        } else if (detail.related.isNotEmpty()) {
            RelatedDialog(
                detail,
                onDismiss = { deleting = false },
                onOne = {
                    deleting = false
                    viewModel.delete(EditScope.ALL)
                },
                onAll = {
                    deleting = false
                    viewModel.deleteWithRelated()
                },
            )
        } else {
            AlertDialog(
                onDismissRequest = { deleting = false },
                title = { Text(if (detail.row.repeating) "Delete all times of this meeting?" else "Delete this event?") },
                text = { Text(tells.ifEmpty { "It is removed from the calendar on the server too." }) },
                confirmButton = {
                    TextButton(onClick = {
                        deleting = false
                        viewModel.delete(EditScope.ALL)
                    }) { Text("Delete") }
                },
                dismissButton = { TextButton(onClick = { deleting = false }) { Text("Cancel") } },
            )
        }
    }
}

/** Some organisers' systems send each time of a repeating meeting as an invitation of its own. */
@Composable
private fun RelatedDialog(detail: EventDetail, onDismiss: () -> Unit, onOne: () -> Unit, onAll: () -> Unit) {
    val others = detail.related.size
    val organiser = detail.organiser?.name ?: "the same organiser"
    val more = if (others == 1) "1 more meeting" else "$others more meetings"
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("Delete a repeating meeting") },
        text = {
            Column {
                Text(
                    "$more with this name from $organiser ${if (others == 1) "is" else "are"} coming up. " +
                        "The organiser may be told that you declined.",
                    Modifier.padding(bottom = 8.dp),
                )
                TextButton(onClick = onOne, Modifier.fillMaxWidth()) {
                    Text(if (detail.row.repeating) "Only this series" else "Only this one")
                }
                TextButton(onClick = onAll, Modifier.fillMaxWidth()) { Text("All ${others + 1} of them") }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
internal fun ScopeDialog(title: String, text: String, onDismiss: () -> Unit, onChosen: (EditScope) -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(title) },
        text = {
            Column {
                if (text.isNotEmpty()) Text(text, Modifier.padding(bottom = 8.dp))
                TextButton(onClick = { onChosen(EditScope.THIS) }, Modifier.fillMaxWidth()) { Text("Only this one") }
                TextButton(onClick = { onChosen(EditScope.ALL) }, Modifier.fillMaxWidth()) { Text("All of them") }
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text("Cancel") } },
    )
}

@Composable
private fun TitleCard(detail: EventDetail, state: EventUiState) {
    val scheme = MaterialTheme.colorScheme
    val row = detail.row
    val (line1, line2) = whenText(
        row.allDay, row.start.atZone(state.zone), row.end.atZone(state.zone), row.firstDay, row.lastDay, state.today,
    )
    val words = listOfNotNull(
        "Cancelled".takeIf { row.cancelled },
        "Tentative".takeIf { row.tentative },
        "Not yet sent".takeIf { row.pending },
    ).joinToString(" · ")
    AppCard(Modifier.padding(horizontal = 16.dp)) {
        Row(Modifier.height(IntrinsicSize.Min).padding(18.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            Box(Modifier.width(5.dp).fillMaxHeight().background(Color(state.colour), CircleShape))
            Column {
                Text(
                    row.title.ifBlank { "(no title)" },
                    style = MaterialTheme.typography.headlineSmall.copy(
                        textDecoration = if (row.cancelled) TextDecoration.LineThrough else TextDecoration.None,
                    ),
                    color = scheme.onSurface,
                )
                Text(line1, Modifier.padding(top = 8.dp), style = MaterialTheme.typography.bodyLarge, color = scheme.onSurface)
                Text(line2, style = MaterialTheme.typography.bodyLarge, color = scheme.onSurfaceVariant)
                if (words.isNotEmpty()) {
                    Text(
                        words,
                        Modifier.padding(top = 4.dp),
                        style = MaterialTheme.typography.bodySmall.copy(fontWeight = FontWeight.SemiBold),
                        color = scheme.secondary,
                    )
                }
            }
        }
    }
}

@Composable
private fun Facts(detail: EventDetail, state: EventUiState) {
    val context = LocalContext.current
    val primary = MaterialTheme.colorScheme.primary
    val draft = detail.draft
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, top = 12.dp)) {
        if (detail.row.location.isNotBlank()) {
            CardRow(
                title = detail.row.location,
                subtitle = "Tap to open in maps",
                onClick = {
                    val place = Uri.encode(detail.row.location)
                    try {
                        context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse("geo:0,0?q=$place")))
                    } catch (e: ActivityNotFoundException) {
                        android.widget.Toast.makeText(context, "No maps app on this phone", android.widget.Toast.LENGTH_SHORT).show()
                    }
                },
                leading = { TintedIcon(BeIcons.Globe, primary) },
                trailing = {},
            )
            RowDivider()
        }
        draft.reminders.sorted().forEach { minutes ->
            CardRow(
                title = reminderLabel(minutes, detail.row.allDay),
                subtitle = "Reminder",
                leading = { TintedIcon(BeIcons.History, primary) },
            )
            RowDivider()
        }
        if (detail.repeatText.isNotBlank()) {
            CardRow(
                title = detail.repeatText,
                subtitle = draft.repeat.until?.let { "Until ${fullDate(it)}" }.orEmpty(),
                leading = { TintedIcon(BeIcons.Sync, primary) },
            )
            RowDivider()
        }
        CardRow(
            title = state.calendarName,
            subtitle = state.account,
            leading = { TintedIcon(BeIcons.Calendar, primary) },
        )
    }
}

@Composable
private fun Notes(notes: String) {
    Column {
        SectionLabel("Notes")
        AppCard(Modifier.padding(horizontal = 16.dp)) {
            Text(
                linked(notes, MaterialTheme.colorScheme.primary),
                Modifier.padding(16.dp),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurface,
            )
        }
    }
}

@Composable
private fun People(detail: EventDetail) {
    val scheme = MaterialTheme.colorScheme
    Column {
        SectionLabel("People")
        AppCard(Modifier.padding(horizontal = 16.dp)) {
            Column(Modifier.padding(vertical = 6.dp)) {
                val organiser = detail.organiser
                if (organiser != null && detail.attendees.none { it.email.equals(organiser.email, ignoreCase = true) }) {
                    Person(organiser, "Organiser", scheme.primary)
                }
                detail.attendees.forEach {
                    val (word, colour) = when (it.answer) {
                        Answer.ACCEPTED -> "Coming" to AppTheme.extended.success
                        Answer.TENTATIVE -> "Maybe" to scheme.secondary
                        Answer.DECLINED -> "Declined" to scheme.error
                        Answer.NEEDS_ACTION, Answer.OTHER -> "No answer" to scheme.onSurfaceVariant
                    }
                    Person(Address(it.name, it.email), word, colour)
                }
            }
        }
    }
}

@Composable
private fun Person(who: Address, word: String, colour: Color) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Avatar(who, size = 38.dp)
        Text(who.name, Modifier.weight(1f), style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
        Tag(word, colour)
    }
}
