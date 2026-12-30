package com.bemail.core.designsystem.icon

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.graphics.vector.addPathNodes
import androidx.compose.ui.unit.dp

private const val SECONDARY_ALPHA = 0.42f

internal class Layer(
    val path: String,
    val secondary: Boolean = false,
    val evenOdd: Boolean = false,
    val stroke: Float = 0f,
)

internal fun duotone(name: String, vararg layers: Layer, viewport: Float = 24f): ImageVector {
    val builder = ImageVector.Builder(name, 24.dp, 24.dp, viewport, viewport)
    for (l in layers) {
        val alpha = if (l.secondary) SECONDARY_ALPHA else 1f
        val stroked = l.stroke > 0f
        builder.addPath(
            pathData = addPathNodes(l.path),
            pathFillType = if (l.evenOdd) PathFillType.EvenOdd else PathFillType.NonZero,
            fill = if (stroked) null else SolidColor(Color.Black),
            fillAlpha = alpha,
            stroke = if (stroked) SolidColor(Color.Black) else null,
            strokeAlpha = alpha,
            strokeLineWidth = l.stroke,
            strokeLineCap = StrokeCap.Round,
            strokeLineJoin = StrokeJoin.Round,
        )
    }
    return builder.build()
}

/** Plain line affordances (back, chevron, close, search, caret) and the two small shapes used in lists. */
object LineIcons {
    private fun line(name: String, path: String, width: Float = 2.2f) = duotone("Line.$name", Layer(path, stroke = width))

    val Plus by lazy { line("Plus", "M12 5v14M5 12h14", 2.6f) }
    val Back by lazy { line("Back", "M19 12H5M11 6l-6 6 6 6") }
    val Chevron by lazy { line("Chevron", "M9 6l6 6-6 6") }
    val Down by lazy { line("Down", "M6 9l6 6 6-6") }
    val Close by lazy { line("Close", "M6 6l12 12M18 6L6 18") }
    val Check by lazy { line("Check", "M5 12.5l4.5 4.5L19 7.5", 2.4f) }
    val Search by lazy { line("Search", "M4.5 11a6.5 6.5 0 1 0 13 0a6.5 6.5 0 1 0-13 0M16 16l4.5 4.5") }
    val NumberedList by lazy { line("NumberedList", "M10 7h10M10 12h10M10 17h10M3.8 5.6L5.4 4.5v5.2M3.6 14.9c.4-1.7 3.1-1.5 3.1.2c0 1.3-3 2.4-3.1 4.1h3.2", 1.8f) }
    val BulletList by lazy { line("BulletList", "M9 7h11M9 12h11M9 17h11M4.5 7h.01M4.5 12h.01M4.5 17h.01") }
    val StarFilled by lazy {
        duotone("StarFilled", Layer("M12 2.5l3 6.2 6.7.9-4.9 4.7 1.2 6.7-6-3.3-6 3.3 1.2-6.7-4.9-4.7 6.7-.9z"))
    }

    /** The scalloped disc used behind the sign-in globe and the download summary. */
    val Scallop by lazy {
        duotone(
            "Scallop",
            Layer("M32 6c4 0 5 3 8 4s6-1 9 2 0 6 1 9 4 4 4 8-3 5-4 8 1 6-2 9-6 0-9 1-4 4-8 4-5-3-8-4-6 1-9-2 0-6-1-9-4-4-4-8 3-5 4-8-1-6 2-9 6 0 9-1 4-4 8-4z"),
            viewport = 64f,
        )
    }
}
