package com.bemail.core.designsystem.component

import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp

/** The extended FAB in its place: bottom end, above the tab bar. */
@Composable
fun BoxScope.ScreenFab(label: String, icon: ImageVector, onClick: () -> Unit) {
    val space = LocalBottomBarSpace.current
    AppFab(
        label,
        icon,
        onClick,
        Modifier
            .align(Alignment.BottomEnd)
            .navigationBarsPadding()
            .padding(end = 20.dp, bottom = if (space > 0.dp) space + 6.dp else 18.dp),
    )
}
