package com.bemail.core.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.vector.PathParser
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.bemail.core.designsystem.component.contrastRatio
import com.bemail.core.designsystem.icon.BeIcons
import com.bemail.core.designsystem.icon.LineIcons
import com.bemail.core.model.Address

/** Initials on the correspondent's colour; decorative. */
@Composable
fun Avatar(address: Address, modifier: Modifier = Modifier, size: Dp = 46.dp) {
    val bg = Color(address.color)
    val fg = if (contrastRatio(Color.White, bg) >= 4.5f) Color.White else Color.Black
    // Initials are part of the picture: they scale with the circle, not with the font setting.
    val fontSize = with(LocalDensity.current) { (size * 0.33f).toSp() }
    Box(modifier.size(size).background(bg, CircleShape).clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        Text(address.initials, color = fg, fontSize = fontSize, lineHeight = fontSize, style = MaterialTheme.typography.titleSmall.copy(fontSize = fontSize, lineHeight = fontSize))
    }
}

/** Everything a message row shows, already formatted. */
data class MessageRowModel(
    val id: String,
    val from: Address,
    val subject: String,
    val preview: String,
    val time: String,
    val unread: Boolean,
    val starred: Boolean,
    val hasAttachments: Boolean,
)

@Composable
fun MessageRow(row: MessageRowModel, onClick: () -> Unit, modifier: Modifier = Modifier, selected: Boolean = false) {
    val scheme = MaterialTheme.colorScheme
    val strong = if (row.unread) FontWeight.SemiBold else FontWeight.Normal
    Row(
        modifier
            .fillMaxWidth()
            .padding(horizontal = 4.dp)
            .clip(RoundedCornerShape(18.dp))
            .background(if (selected) scheme.primary.copy(alpha = 0.14f) else Color.Transparent)
            .clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Avatar(row.from)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(7.dp)) {
                if (row.unread) {
                    Box(Modifier.size(8.dp).background(scheme.primary, CircleShape).semantics { contentDescription = "Unread" })
                }
                Text(
                    row.from.name,
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.titleSmall.copy(fontWeight = if (row.unread) FontWeight.SemiBold else FontWeight.Medium),
                    color = scheme.onSurface,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    row.time,
                    style = MaterialTheme.typography.bodySmall.copy(fontSize = 12.sp, fontWeight = strong),
                    color = if (row.unread) scheme.primary else scheme.onSurfaceVariant,
                    maxLines = 1,
                )
            }
            Text(
                row.subject,
                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = strong),
                color = scheme.onSurface,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    row.preview,
                    Modifier.weight(1f),
                    style = MaterialTheme.typography.bodySmall,
                    color = scheme.onSurfaceVariant,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (row.hasAttachments) {
                    Icon(BeIcons.Clip, contentDescription = "Has attachments", Modifier.size(16.dp), tint = scheme.onSurfaceVariant)
                }
                if (row.starred) {
                    Icon(LineIcons.StarFilled, contentDescription = "Starred", Modifier.size(16.dp), tint = scheme.secondary)
                }
            }
        }
    }
}

private class Scene(val sky: Long, val hill: Long, val near: Long, val sun: Long, val sunX: Float, val houseX: Float)

private val Scenes = listOf(
    Scene(0xFFF2C14E, 0xFF5B3FA8, 0xFF2B1F5C, 0xFFFFF4DC, 112f, 34f),
    Scene(0xFF7FD1C4, 0xFF14606B, 0xFF0C3A42, 0xFFFFF4DC, 44f, 96f),
    Scene(0xFFE0864A, 0xFF8A2D3B, 0xFF431420, 0xFFFFE3B0, 82f, 30f),
)

/** The drawn stand-in for a demo photo attachment. */
@Composable
fun DemoPicture(index: Int, description: String, modifier: Modifier = Modifier) {
    val scene = Scenes[Math.floorMod(index, Scenes.size)]
    val hill = PathParser().parsePathString("M0 74C30 52 62 58 90 70s48 8 70-6v56H0z").toPath()
    val near = PathParser().parsePathString("M0 98c40-14 90-10 160 2v20H0z").toPath()
    val house = PathParser().parsePathString("M${scene.houseX} 94v-18l16-13 16 13v18z").toPath()
    Canvas(modifier.clip(RoundedCornerShape(16.dp)).semantics { contentDescription = description }) {
        drawRect(Color(scene.sky))
        // A 160 x 120 picture, scaled to cover.
        val k = maxOf(size.width / 160f, size.height / 120f)
        translate((size.width - 160f * k) / 2, (size.height - 120f * k) / 2) {
            scale(k, k, pivot = Offset.Zero) {
                drawCircle(Color(scene.sun), radius = 15f, center = Offset(scene.sunX, 42f))
                drawPath(hill, Color(scene.hill))
                drawPath(near, Color(scene.near))
                drawPath(house, Color(scene.sun).copy(alpha = 0.9f))
            }
        }
    }
}
