package io.github.porchside.films

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import io.github.porchside.base.Home
import io.github.porchside.base.Room
import io.github.porchside.base.Route
import io.github.porchside.core.Show
import io.github.porchside.core.Title
import io.github.porchside.core.titleMatches
import io.github.porchside.look.Choose
import io.github.porchside.look.Field
import io.github.porchside.look.Heading
import io.github.porchside.look.Muted
import io.github.porchside.look.Nothing
import io.github.porchside.look.Problem
import io.github.porchside.look.Space
import io.github.porchside.pages.GridPage
import io.github.porchside.pages.wide

private class Item(val title: String, val film: Title? = null, val show: Show? = null) {
    val key = film?.key ?: "show $title"
}

@Composable
fun MoviesPage(home: Home) {
    var words by rememberSaveable { mutableStateOf("") }
    var kind by rememberSaveable { mutableStateOf("all") }
    LaunchedEffect(Unit) { home.loadFilms() }
    val shelf = home.shelf
    val films = shelf?.films.orEmpty().filter { kind != "shows" }.map { Item(it.title, film = it) }
    val shows = shelf?.shows.orEmpty().filter { kind != "films" }.map { Item(it.title, show = it) }
    val shown = (films + shows).filter { words.isEmpty() || titleMatches(it.title, words) }.sortedBy { it.title.lowercase() }

    GridPage("Movies", least = 118.dp, onRefresh = home::loadFilms) {
        if (home.problem.isNotEmpty()) wide { Problem(home.problem) }
        if (shelf == null) {
            wide { if (home.problem.isEmpty()) Box(Modifier.padding(40.dp), Alignment.Center) { CircularProgressIndicator() } }
            return@GridPage
        }
        if (shelf.films.isEmpty() && shelf.shows.isEmpty()) {
            wide {
                if (home.user.isAdmin) {
                    val text = "Choose a folder with movies or shows on any of your devices. Subtitles next to them are found as well."
                    Nothing("No movies yet", text, "Open Settings") { home.go(Room.SETTINGS) }
                } else {
                    Nothing("No movies yet", "When someone shares movies with you, they appear here.")
                }
            }
            return@GridPage
        }
        wide("find") { Field("Find a title", words, last = true) { words = it } }
        if (words.isEmpty() && kind == "all" && shelf.carryOn.isNotEmpty()) {
            wide("carry on") { Heading("Carry on watching") }
            wide("started") {
                LazyRow(horizontalArrangement = Arrangement.spacedBy(Space.gap)) {
                    items(shelf.carryOn.take(12), { it.key }) { FilmCard(home, it, it.title, Modifier.width(126.dp), onShelf = true) }
                }
            }
            wide("everything") { Heading("Everything") }
        }
        if (shelf.films.isNotEmpty() && shelf.shows.isNotEmpty()) {
            wide("kinds") { Choose(listOf("all" to "All", "films" to "Films", "shows" to "Shows"), kind) { kind = it } }
        }
        items(shown, { it.key }) { item ->
            item.film?.let { FilmCard(home, it, it.title) }
            item.show?.let { ShowCard(home, it) }
        }
        if (shown.isEmpty()) wide { Muted("Nothing matches “$words”.") }
    }
}

@Composable
private fun ShowCard(home: Home, show: Show) {
    val episodes = show.seasons.flatMap { it.episodes }
    val item = (episodes.find { it.copies.first().poster } ?: episodes.first()).copies.first()
    val about = "${episodes.size} ${if (episodes.size == 1) "episode" else "episodes"}"
    CoverCard(show.title, about, { home.open(Route.Show(show.title)) }, tag = "show ${show.title}") { Poster(home, item, show.title, "Show") }
}

@Composable
fun ShowPage(home: Home, title: String) {
    val show = home.shelf?.shows?.find { it.title == title }
    GridPage(title, home::back, 118.dp, home::loadFilms) {
        if (show == null) wide { Muted("This show isn't in your library.") }
        for (season in show?.seasons.orEmpty()) {
            wide("season ${season.number}") { Heading("Season ${season.number}") }
            items(season.episodes, { it.key }) { FilmCard(home, it, "Episode ${it.copies.first().episode ?: 0}", onShow = true) }
        }
    }
}
