package io.github.porchside.look

import android.content.Context
import android.content.pm.PackageManager
import androidx.activity.compose.LocalActivity
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.DialogWindowProvider
import androidx.core.view.WindowCompat
import io.github.porchside.R

/** The same colours as on the website. */
@Immutable
class Colours(
    val ground: Color, val surface: Color, val raised: Color, val backdrop: Color, val ink: Color, val muted: Color, val hairline: Color,
    val leaf: Color, val onLeaf: Color, val softLeaf: Color, val lamp: Color, val lampGlow: Color, val danger: Color, val softDanger: Color,
    val body: Color, val bay: Color, val darkScreen: Color, val darkLight: Color, val detail: Color,
)

private val light = Colours(
    ground = Color(0xFFEEF1EE), surface = Color(0xFFFBFCFA), raised = Color(0xFFFFFFFF), backdrop = Color(0xFFDFE6E1),
    ink = Color(0xFF16211D), muted = Color(0xFF55645E), hairline = Color(0xFFD5DDD8), leaf = Color(0xFF17594A), onLeaf = Color(0xFFFFFFFF),
    softLeaf = Color(0xFFD9E8E2), lamp = Color(0xFFE89B0C), lampGlow = Color(0x80FFBE46), danger = Color(0xFFAB3126), softDanger = Color(0xFFF7E0DC),
    body = Color(0xFF4B5D55), bay = Color(0xFF3A4A43), darkScreen = Color(0xFF36463F), darkLight = Color(0xFF6D7F77), detail = Color(0xFF7D8F87),
)

val night = Colours(
    ground = Color(0xFF0F1715), surface = Color(0xFF17211E), raised = Color(0xFF1F2B27), backdrop = Color(0xFF121C19),
    ink = Color(0xFFE8EEEA), muted = Color(0xFF9AABA3), hairline = Color(0xFF2B3934), leaf = Color(0xFF7FD1B5), onLeaf = Color(0xFF08211A),
    softLeaf = Color(0xFF20382F), lamp = Color(0xFFFFC04D), lampGlow = Color(0x47FFB946), danger = Color(0xFFFF9B8C), softDanger = Color(0xFF3D2421),
    body = Color(0xFF3A4B44), bay = Color(0xFF2A3732), darkScreen = Color(0xFF18211E), darkLight = Color(0xFF55665F), detail = Color(0xFF5D6F67),
)

private val LocalColours = staticCompositionLocalOf { light }

val colours: Colours @Composable get() = LocalColours.current

/** Never changes while the app runs. */
var isTv = false
    private set

fun lookAtDevice(context: Context) {
    isTv = context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
}

/** Distances that fit a phone in the hand or a TV across the room. */
object Space {
    val gap get() = if (isTv) 18.dp else 14.dp
    val inset = 14.dp
    val card = RoundedCornerShape(20.dp)
    val small = RoundedCornerShape(12.dp)
}

/** The letters of the website's headings. */
val headingFont = FontFamily(Font(R.font.heading, FontWeight.Bold))

object Words {
    private fun heading(size: Int) = TextStyle(fontFamily = headingFont, fontWeight = FontWeight.Bold, fontSize = size.sp, letterSpacing = (-0.015).em)
    val page = heading(30)
    val section = heading(21)
    val card = heading(17)
    val file = heading(14)
    val small = TextStyle(fontSize = 13.sp, lineHeight = 18.sp)
    val code = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 13.sp, lineHeight = 19.sp)
}

@Composable
fun Look(appearance: String, content: @Composable () -> Unit) {
    // A bright wall is too much in a dark living room.
    val isDark = when (appearance) {
        "light" -> false
        "dark" -> true
        else -> isTv || isSystemInDarkTheme()
    }
    Colouring(if (isDark) night else light, isDark, content)
}

/** Films, terminals and screens are always dark. */
@Composable
fun Dark(content: @Composable () -> Unit) = Colouring(night, true, content)

@Composable
private fun Colouring(all: Colours, isDark: Boolean, content: @Composable () -> Unit) {
    SeeBars(isDark)
    val base = if (isDark) darkColorScheme() else lightColorScheme()
    val scheme = base.copy(
        primary = all.leaf, onPrimary = all.onLeaf, primaryContainer = all.softLeaf, onPrimaryContainer = all.ink,
        secondary = all.leaf, onSecondary = all.onLeaf, secondaryContainer = all.softLeaf, onSecondaryContainer = all.ink,
        tertiary = all.lamp, background = all.ground, onBackground = all.ink, surface = all.surface, onSurface = all.ink,
        surfaceVariant = all.backdrop, onSurfaceVariant = all.muted, surfaceTint = all.surface, surfaceContainerLowest = all.surface,
        surfaceContainerLow = all.surface, surfaceContainer = all.surface, surfaceContainerHigh = all.raised, surfaceContainerHighest = all.raised,
        outline = all.muted, outlineVariant = all.hairline, error = all.danger, errorContainer = all.softDanger, onErrorContainer = all.danger,
    )
    MaterialTheme(colorScheme = scheme, typography = Typography(headlineSmall = Words.section, titleLarge = Words.section)) {
        CompositionLocalProvider(
            LocalColours provides all, LocalContentColor provides all.ink,
            LocalTextStyle provides TextStyle(fontSize = 16.sp, lineHeight = 23.sp), content = content,
        )
    }
}

/** Makes the clock and the battery dark on light pages, and the other way round. */
@Composable
fun SeeBars(isDark: Boolean) {
    val view = LocalView.current
    val window = (view.parent as? DialogWindowProvider)?.window ?: LocalActivity.current?.window ?: return
    DisposableEffect(window, isDark) {
        val bars = WindowCompat.getInsetsController(window, view)
        val before = bars.isAppearanceLightStatusBars
        val show = { isLight: Boolean ->
            bars.isAppearanceLightStatusBars = isLight
            bars.isAppearanceLightNavigationBars = isLight
        }
        show(!isDark)
        onDispose { show(before) }
    }
}
