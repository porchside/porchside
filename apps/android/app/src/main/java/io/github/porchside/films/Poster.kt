package io.github.porchside.films

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.Route
import io.github.porchside.core.Media
import io.github.porchside.core.Title
import io.github.porchside.core.finished
import io.github.porchside.core.mediaLabel
import io.github.porchside.core.posterColours
import io.github.porchside.core.watched
import io.github.porchside.look.Action
import io.github.porchside.look.Menu
import io.github.porchside.look.Muted
import io.github.porchside.look.Photo
import io.github.porchside.look.Space
import io.github.porchside.look.Tile
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import io.github.porchside.look.night

/** Red, green and blue in one number. */
fun colour(number: UInt) = Color(0xFF000000L or number.toLong())

/** The picture of a film. Those without one get their own, always the same. */
@Composable
fun Poster(home: Home, item: Media, title: String, note: String) = Box(
    Modifier.fillMaxWidth().aspectRatio(2f / 3f).clip(Space.small).clearAndSetSemantics {},
) {
    if (item.poster) Photo(home, home.server.posterAddress(item.id), 200.dp, Modifier.fillMaxSize()) { Made(title, note) } else Made(title, note)
}

@Composable
private fun Made(title: String, note: String) = BoxWithConstraints(Modifier.fillMaxSize()) {
    val all = remember(title) { posterColours(title) }
    val (top, bottom) = colour(all.top) to colour(all.bottom)
    Canvas(Modifier.fillMaxSize()) {
        drawRect(Brush.verticalGradient(listOf(top, bottom)))
        drawCircle(lerp(top, night.lamp, 0.5f).copy(alpha = 0.6f), size.width * 0.36f, Offset(size.width * 0.82f, size.width * 0.5f))
    }
    val unit = with(LocalDensity.current) { (maxWidth * 0.01f).toSp() }
    Column(Modifier.align(Alignment.BottomStart).padding(maxWidth * 0.09f), Arrangement.spacedBy(maxWidth * 0.03f)) {
        Text(title, color = Color.White, style = Words.card.copy(fontSize = unit * 13, lineHeight = unit * 14), maxLines = 5, overflow = TextOverflow.Ellipsis)
        if (note.isNotEmpty()) Text(note, color = Color.White.copy(alpha = 0.85f), fontSize = unit * 7.5f, lineHeight = unit * 9)
    }
}

/** One film or episode, with how far someone has come. */
@Composable
fun FilmCard(home: Home, title: Title, name: String, modifier: Modifier = Modifier, onShow: Boolean = false, onShelf: Boolean = false) {
    val item = title.copies.first()
    var isOpen by remember { mutableStateOf(false) }
    val about = when {
        !item.online -> "${item.device} is off"
        // On the page of its show, an episode is already named by its number.
        item.episode != null -> if (onShow) "" else mediaLabel(item)
        else -> item.year?.toString() ?: ""
    }
    Box(modifier) {
        CoverCard(name, about, { home.open(Route.Film(item.id)) }, { isOpen = true }, item.online, "film $name", "${if (onShelf) "shelf" else "film"} ${title.key}") {
            val note = when {
                // The line stays free for how far someone has come.
                finished(item) || watched(item) > 0.01 -> "\u00a0"
                item.episode == null -> item.year?.toString() ?: ""
                else -> "S${item.season ?: 1} E${item.episode}"
            }
            Poster(home, item, title.title, note)
            Progress(item, Modifier.align(Alignment.BottomCenter))
        }
        val copies = title.copies.filter { it.online }
        Menu(copies.map { copy -> Action("Play from ${copy.device}", R.drawable.sign_play) { home.open(Route.Film(copy.id)) } }, isOpen) { isOpen = false }
    }
}

@Composable
private fun Progress(item: Media, modifier: Modifier) {
    if (finished(item)) {
        Box(modifier.fillMaxWidth().padding(8.dp), Alignment.CenterEnd) {
            Text("Watched", Modifier.background(colours.raised, Space.card).padding(9.dp, 3.dp), style = Words.small)
        }
    } else if (watched(item) > 0.01) {
        Box(modifier.fillMaxWidth().padding(10.dp).height(5.dp).clip(Space.card).background(Color.Black.copy(alpha = 0.45f))) {
            Box(Modifier.fillMaxHeight().fillMaxWidth(watched(item).toFloat()).background(night.lamp))
        }
    }
}

/** A picture with words below it. */
@Composable
fun CoverCard(
    name: String, about: String, onClick: () -> Unit, onHold: (() -> Unit)? = null, enabled: Boolean = true, tag: String, spot: String = tag,
    cover: @Composable BoxScope.() -> Unit,
) = Tile(onClick, Modifier.fillMaxWidth().testTag(tag), onHold, enabled, plain = true, shape = Space.small, spot = spot) {
    Box(content = cover)
    Column(Modifier.padding(if (isTv) 9.dp else 4.dp, 7.dp)) {
        Text(name, style = Words.card, maxLines = 2, overflow = TextOverflow.Ellipsis)
        Muted(about, small = true)
    }
}
