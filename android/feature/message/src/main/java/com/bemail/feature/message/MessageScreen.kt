package com.bemail.feature.message

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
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
import com.bemail.core.model.Attachment
import com.bemail.core.ui.Avatar
import com.bemail.core.ui.DemoPicture
import com.bemail.core.ui.MessageRow
import com.bemail.core.ui.fileSize

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun MessageScreen(
    viewModel: MessageViewModel,
    onBack: () -> Unit,
    onReply: (String) -> Unit,
    onForward: (String) -> Unit,
    onOpenMessage: (String) -> Unit,
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val listState = rememberLazyListState()
    var moving by rememberSaveable { mutableStateOf(false) }
    val message = state.message

    Box(Modifier.fillMaxSize()) {
        HidingTopBarScaffold(
            listState = listState,
            extraBottom = 86.dp,
            topBar = {
                PillTopBar(
                    title = message?.summary?.subject.orEmpty(),
                    subtitle = state.place,
                    navigation = { PillIconButton(LineIcons.Back, "Back", onBack) },
                    action = { PillIconButton(BeIcons.Archive, "Archive", { viewModel.archive(); onBack() }) },
                )
            },
        ) { padding ->
            LazyColumn(Modifier.fillMaxSize(), state = listState, contentPadding = padding) {
                if (message == null) return@LazyColumn
                item(key = "body") {
                    AppCard(Modifier.padding(horizontal = 16.dp)) {
                        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                            Header(state, viewModel::toggleStar)
                            val html = message.bodyHtml
                            if (html != null) {
                                HtmlBody(html)
                            } else {
                                SelectionContainer {
                                    Text(message.bodyText, style = MaterialTheme.typography.bodyLarge, color = MaterialTheme.colorScheme.onSurface)
                                }
                            }
                        }
                    }
                }
                if (message.attachments.isNotEmpty()) {
                    item(key = "attachments") { Attachments(message.attachments, viewModel::download) }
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
                PillButton("Reply", { onReply(message.id) }, Modifier.weight(1f), BeIcons.Reply, height = 52.dp)
                PillIconButton(BeIcons.Forward, "Forward", { onForward(message.id) })
                PillIconButton(BeIcons.Folder, "Move to folder", { moving = true })
                PillIconButton(BeIcons.Trash, "Delete", { viewModel.delete(); onBack() }, tint = MaterialTheme.colorScheme.error)
            }
        }
    }

    if (moving) {
        ModalBottomSheet(onDismissRequest = { moving = false }) {
            Column(Modifier.verticalScroll(rememberScrollState()).padding(bottom = 24.dp)) {
                SectionLabel("Move to")
                state.folders.forEach { folder ->
                    CardRow(
                        title = folder.name,
                        subtitle = "",
                        onClick = {
                            moving = false
                            viewModel.moveTo(folder)
                            onBack()
                        },
                        leading = { TintedIcon(BeIcons.Folder, MaterialTheme.colorScheme.primary) },
                    )
                }
            }
        }
    }
}

@Composable
private fun Header(state: MessageState, onStar: () -> Unit) {
    val message = state.message ?: return
    val scheme = MaterialTheme.colorScheme
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Avatar(message.summary.from, size = 48.dp)
        Column(Modifier.weight(1f)) {
            Text(message.summary.from.name, style = MaterialTheme.typography.titleMedium, color = scheme.onSurface)
            Text("${state.recipients} · ${state.time}", style = MaterialTheme.typography.bodySmall, color = scheme.onSurfaceVariant)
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
}

@Composable
private fun Attachments(attachments: List<Attachment>, onDownload: () -> Unit) {
    val total = fileSize(attachments.sumOf { it.sizeBytes })
    val noun = if (attachments.size == 1) "attachment" else "attachments"
    SectionLabel("${attachments.size} $noun · $total")
    AppCard(Modifier.padding(horizontal = 16.dp)) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            val images = attachments.filter { it.isImage }
            images.chunked(3).forEachIndexed { rowIndex, row ->
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    row.forEachIndexed { i, image ->
                        DemoPicture(
                            rowIndex * 3 + i,
                            image.name,
                            Modifier.weight(1f).aspectRatio(1.1f).clickable(onClickLabel = "Open", onClick = onDownload),
                        )
                    }
                    repeat(3 - row.size) { Box(Modifier.weight(1f)) }
                }
            }
            attachments.filterNot { it.isImage }.forEach { file ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    TintedIcon(BeIcons.Options, MaterialTheme.colorScheme.primary)
                    Column(Modifier.weight(1f)) {
                        Text(file.name, style = MaterialTheme.typography.titleSmall, color = MaterialTheme.colorScheme.onSurface)
                        Text(fileSize(file.sizeBytes), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
                    }
                    PillIconButton(
                        BeIcons.Downloads,
                        "Download ${file.name}",
                        onDownload,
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
