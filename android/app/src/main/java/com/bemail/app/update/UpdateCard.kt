package com.bemail.app.update

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.component.AppCard
import com.bemail.core.designsystem.component.CardRow
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.ui.fileSize

private fun words(state: UpdateState): Pair<String, String>? = when (state) {
    is UpdateState.None, UpdateState.Checking -> null
    is UpdateState.Available -> "beMAIL ${state.version} is available" to "Tap to download it, ${fileSize(state.size)}"
    is UpdateState.Downloading -> if (state.asked) "Downloading beMAIL ${state.version}" to "${state.percent} %" else null
    is UpdateState.Ready -> "beMAIL ${state.version} is ready" to "Tap to install it. beMAIL closes for a moment."
    is UpdateState.Installing -> "Installing beMAIL ${state.version}" to "beMAIL closes when it is done"
    is UpdateState.Failed -> "The update did not work" to "${state.reason}. Tap to try again."
}

/** At the top of the inbox, when there is something to do or to know. */
@Composable
fun UpdateCard(state: UpdateState, onAdvance: () -> Unit) {
    val (title, text) = words(state) ?: return
    val scheme = MaterialTheme.colorScheme
    val waiting = state is UpdateState.Downloading || state is UpdateState.Installing
    AppCard(Modifier.padding(start = 16.dp, end = 16.dp, bottom = 8.dp)) {
        Column {
            CardRow(
                title, text,
                onClick = if (waiting) null else onAdvance,
                leading = { TintedIcon(BeIcons.Downloads, if (state is UpdateState.Failed) scheme.error else scheme.primary) },
            )
            if (state is UpdateState.Downloading) {
                LinearProgressIndicator({ state.percent / 100f }, Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, bottom = 14.dp))
            }
        }
    }
}

/** The same for the row under More, which always says something. */
fun updateStatus(state: UpdateState): String = when (state) {
    is UpdateState.None -> if (state.checked) "You have the newest version" else "Look for a new version now"
    UpdateState.Checking -> "Looking"
    is UpdateState.Downloading -> "Downloading ${state.version}, ${state.percent} %"
    else -> words(state)?.let { (title, text) -> "$title. $text" }.orEmpty()
}
