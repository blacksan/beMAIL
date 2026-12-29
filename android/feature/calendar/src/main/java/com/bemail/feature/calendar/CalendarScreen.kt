package com.bemail.feature.calendar

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.component.EmptyState
import com.bemail.core.designsystem.component.PillTopBar
import com.bemail.core.designsystem.component.TintedIcon
import com.bemail.core.designsystem.icon.BeIcons

/** The calendar tab. Empty until the calendar is built. */
@Composable
fun CalendarScreen() {
    Column(Modifier.fillMaxSize()) {
        PillTopBar(
            "Calendar",
            navigation = { TintedIcon(BeIcons.Calendar, MaterialTheme.colorScheme.primary, size = 52.dp, iconSize = 28.dp) },
        )
        EmptyState(BeIcons.Calendar, "No calendar yet", "Your events will show here.")
    }
}
