package io.github.porchside.look

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import io.github.porchside.core.Outline
import io.github.porchside.core.Paint
import io.github.porchside.core.Spot
import io.github.porchside.core.drawDevice

private val Spot.offset get() = Offset(x.toFloat(), y.toFloat())

/** A drawing of a device. Its screen or lamp shines if it is on. */
@Composable
fun DeviceArt(shape: String, modifier: Modifier = Modifier, on: Boolean = true) {
    val strokes = remember(shape) { drawDevice(shape) }
    val colours = colours
    Canvas(modifier.aspectRatio(200f / 130f).alpha(if (on) 1f else 0.55f).clearAndSetSemantics {}) {
        val scale = minOf(size.width / 200, size.height / 130)
        translate((size.width - 200 * scale) / 2, (size.height - 130 * scale) / 2) {
            scale(scale, Offset.Zero) {
                if (on) {
                    val glow = Brush.radialGradient(listOf(colours.lampGlow, Color.Transparent), Offset(100f, 72f), 100f)
                    scale(1f, 0.68f, Offset(100f, 72f)) { drawCircle(glow, 100f, Offset(100f, 72f)) }
                }
                drawLine(colours.ink.copy(alpha = 0.18f), Offset(14f, 116f), Offset(186f, 116f), 2f, StrokeCap.Round)
                for (stroke in strokes) {
                    val colour = when (stroke.paint) {
                        Paint.BODY -> colours.body
                        Paint.BAY -> colours.bay
                        Paint.SCREEN -> if (on) colours.lamp else colours.darkScreen
                        Paint.LIGHT -> if (on) colours.lamp else colours.darkLight
                        Paint.DETAIL -> colours.detail
                    }
                    draw(stroke.outline, colour)
                }
            }
        }
    }
}

private fun DrawScope.draw(outline: Outline, colour: Color) = when (outline) {
    is Outline.Box -> drawRoundRect(
        colour, Offset(outline.x.toFloat(), outline.y.toFloat()), Size(outline.width.toFloat(), outline.height.toFloat()),
        CornerRadius(outline.round.toFloat()),
    )
    is Outline.Circle -> drawCircle(colour, outline.radius.toFloat(), Offset(outline.x.toFloat(), outline.y.toFloat()))
    is Outline.Corners -> drawPath(polygon(outline.spots.map { it.offset }), colour)
    is Outline.Line -> drawLine(colour, outline.from.offset, outline.to.offset, 2.5f, StrokeCap.Round)
}

private fun polygon(corners: List<Offset>) = Path().apply {
    corners.forEachIndexed { place, (x, y) -> if (place == 0) moveTo(x, y) else lineTo(x, y) }
    close()
}

/** The house, with its light on. */
@Composable
fun Logo(size: Dp = 34.dp, modifier: Modifier = Modifier) {
    val colours = colours
    Row(
        modifier.clearAndSetSemantics { contentDescription = "Porchside" },
        Arrangement.spacedBy(size * 0.28f), Alignment.CenterVertically,
    ) {
        Canvas(Modifier.size(size)) {
            scale(this.size.width / 48, Offset.Zero) {
                val walls = Path().apply {
                    moveTo(6f, 21f); lineTo(24f, 7f); lineTo(42f, 21f)
                    moveTo(11f, 24f); lineTo(11f, 40f)
                    moveTo(37f, 24f); lineTo(37f, 40f)
                    moveTo(6f, 40f); lineTo(42f, 40f)
                }
                drawPath(walls, colours.leaf, style = Stroke(4f, cap = StrokeCap.Round, join = StrokeJoin.Round))
                drawCircle(colours.lamp, 5f, Offset(24f, 26f))
            }
        }
        Text("Porchside", style = Words.page.copy(fontSize = (size.value * 0.76f).sp))
    }
}

/** A picture for the camera of a phone. */
@Composable
fun Squares(rows: List<String>, modifier: Modifier = Modifier) {
    Canvas(
        modifier
            .aspectRatio(1f)
            .background(Color.White, Space.card)
            .padding(16.dp)
            .semantics { contentDescription = "A picture for the camera of a phone"; testTag = "squares" },
    ) {
        val side = size.width / rows.size
        rows.forEachIndexed { y, row ->
            row.forEachIndexed { x, square ->
                // A little larger, so that there are no gaps between them.
                if (square == '1') drawRect(Color.Black, Offset(x * side, y * side), Size(side + 0.6f, side + 0.6f))
            }
        }
    }
}
