package com.bemail.core.designsystem.component

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawWithContent
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.bemail.core.designsystem.theme.AppTheme
import com.bemail.core.designsystem.theme.CardCorner

/** The one card of the app: 24 dp corners, 1 dp outline and a soft shadow in both themes. */
@Composable
fun AppCard(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) {
    val x = AppTheme.extended
    val shape = RoundedCornerShape(CardCorner)
    Column(
        modifier
            .fillMaxWidth()
            .shadow(if (AppTheme.isDark) 4.dp else 3.dp, shape, clip = false, ambientColor = x.cardShadow, spotColor = x.cardShadow)
            .background(MaterialTheme.colorScheme.surfaceContainerLow, shape)
            .border(BorderStroke(1.dp, x.cardOutline), shape)
            .clip(shape),
        content = content,
    )
}

/**
 * One row's slice of a card, so that long lists stay lazy and still read as a single card: rounded and outlined only
 * where the slice is the card's edge.
 */
@Composable
fun Modifier.cardSlice(first: Boolean, last: Boolean): Modifier {
    val x = AppTheme.extended
    val top: Dp = if (first) CardCorner else 0.dp
    val bottom: Dp = if (last) CardCorner else 0.dp
    return this
        .fillMaxWidth()
        .clip(RoundedCornerShape(topStart = top, topEnd = top, bottomStart = bottom, bottomEnd = bottom))
        .background(MaterialTheme.colorScheme.surfaceContainerLow)
        .drawWithContent {
            drawContent()
            val r = CardCorner.toPx()
            val w = 1.dp.toPx()
            // Extend the outline past the inner edges and clip it away there.
            val from = if (first) w / 2 else -2 * r
            val to = if (last) size.height - w / 2 else size.height + 2 * r
            clipRect {
                drawRoundRect(
                    color = x.cardOutline,
                    topLeft = Offset(w / 2, from),
                    size = Size(size.width - w, to - from),
                    cornerRadius = CornerRadius(r, r),
                    style = Stroke(w),
                )
            }
        }
}

@Composable
fun RowDivider(inset: Dp = 16.dp) {
    HorizontalDivider(Modifier.padding(horizontal = inset), color = MaterialTheme.colorScheme.outlineVariant)
}
