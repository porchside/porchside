package io.github.porchside.pages

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationRail
import androidx.compose.material3.NavigationRailItem
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.movableContentOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveableStateHolder
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.platform.LocalWindowInfo
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.repeatOnLifecycle
import io.github.porchside.R
import io.github.porchside.base.Door
import io.github.porchside.base.Home
import io.github.porchside.base.Note
import io.github.porchside.base.Room
import io.github.porchside.base.Route
import io.github.porchside.base.rememberNearby
import io.github.porchside.files.FilesPage
import io.github.porchside.files.TransferPill
import io.github.porchside.files.Viewer
import io.github.porchside.films.MoviesPage
import io.github.porchside.films.PlayerPage
import io.github.porchside.films.ShowPage
import io.github.porchside.look.Dark
import io.github.porchside.look.LocalNotes
import io.github.porchside.look.LocalSpot
import io.github.porchside.look.Sign
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import io.github.porchside.look.rememberSpot
import io.github.porchside.look.ring
import io.github.porchside.screen.ScreenPage
import io.github.porchside.settings.SettingsPage
import io.github.porchside.settings.Licences
import io.github.porchside.settings.PartPage
import io.github.porchside.terminal.TerminalPage
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

private val rooms = listOf(
    Triple(Room.DEVICES, "Devices", R.drawable.sign_house),
    Triple(Room.MOVIES, "Movies", R.drawable.sign_clapperboard),
    Triple(Room.SETTINGS, "Settings", R.drawable.sign_settings),
)

/** The three parts of the app, and the pages on top of them. */
@Composable
fun Rooms(door: Door, home: Home) {
    val lifecycle = LocalLifecycleOwner.current
    val nearby = rememberNearby()
    LaunchedEffect(home) {
        // Someone may have signed in before Android wanted to know this, or changed their mind.
        nearby.ask(home.server.address())
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            home.greet()
            launch { home.loadFilms() }
            // So that the lamps show which devices are on right now.
            while (true) {
                home.loadDevices()
                delay(15_000)
                if (home.shelf == null) home.loadFilms()
            }
        }
    }
    val route = home.path.lastOrNull()
    BackHandler(home.path.isNotEmpty()) { home.back() }
    BackHandler(home.path.isEmpty() && home.room != Room.DEVICES) { home.go(Room.DEVICES) }

    val kept = rememberSaveableStateHolder()
    // Turning a phone moves the page to another place, with everything that someone did there.
    val movable = remember {
        movableContentOf { place: String, there: Route? ->
            kept.SaveableStateProvider(place) {
                CompositionLocalProvider(LocalSpot provides rememberSpot(), LocalNotes provides { Notes(home) }) { Page(door, home, there) }
            }
        }
    }
    val page: @Composable () -> Unit = { movable("${home.room} ${home.path.size} $route", route) }
    val isWide = with(LocalWindowInfo.current.containerDpSize) { width >= 600.dp && height >= 360.dp }
    Box(Modifier.fillMaxSize()) {
        when {
            route?.isWhole == true -> page()
            isWide || isTv -> Row {
                NavigationRail(containerColor = colours.surface) {
                    Column(if (isTv) Modifier.padding(start = 14.dp, top = 28.dp, end = 4.dp) else Modifier.padding(top = 16.dp), Arrangement.spacedBy(8.dp)) {
                        for ((room, name, sign) in rooms) {
                            val source = remember { MutableInteractionSource() }
                            val isFocused by source.collectIsFocusedAsState()
                            NavigationRailItem(
                                home.room == room, { home.go(room) }, { Sign(sign) }, label = { Text(name) }, interactionSource = source,
                                modifier = Modifier.testTag("room $name").ring(isFocused, Space.small, colours.lamp),
                            )
                        }
                    }
                }
                // Some TVs cut off a little at the edges.
                Box(Modifier.weight(1f).then(if (isTv) Modifier.padding(top = 18.dp, end = 26.dp) else Modifier)) { page() }
            }
            else -> Column {
                Box(Modifier.weight(1f)) { page() }
                NavigationBar(containerColor = colours.surface) {
                    for ((room, name, sign) in rooms) {
                        NavigationBarItem(
                            home.room == room, { home.go(room) }, { Sign(sign) }, label = { Text(name) }, modifier = Modifier.testTag("room $name"),
                        )
                    }
                }
            }
        }
        if (route?.isWhole != true) TransferPill(home, Modifier.align(Alignment.BottomCenter).padding(bottom = if (isWide) 20.dp else 110.dp))
        Notes(home)
    }
}

@Composable
private fun Page(door: Door, home: Home, route: Route?) = when (route) {
    null -> when (home.room) {
        Room.DEVICES -> DevicesPage(home)
        Room.MOVIES -> MoviesPage(home)
        Room.SETTINGS -> SettingsPage(home)
    }
    is Route.DevicePage -> DevicePage(home, route.id)
    is Route.Files -> FilesPage(home, route.device, route.path)
    is Route.Show -> ShowPage(home, route.title)
    is Route.Settings -> PartPage(door, home, route.part)
    Route.Licences -> Licences(home)
    is Route.File -> Viewer(home, route.name, route.address, route.kind)
    is Route.Film -> Dark { PlayerPage(home, route.id) }
    is Route.Screen -> Dark { ScreenPage(home, route.device) }
    is Route.Terminal -> Dark { TerminalPage(home, route.device) }
}

/** Something that happened, for a few seconds. */
@Composable
private fun Notes(home: Home) {
    var last by remember { mutableStateOf<Note?>(null) }
    val note = home.note
    if (note != null) last = note
    LaunchedEffect(note) {
        if (note == null) return@LaunchedEffect
        delay(if (note.bad) 7_000 else 3_500)
        home.forget(note)
    }
    Box(Modifier.fillMaxWidth().safeDrawingPadding().padding(14.dp), Alignment.TopCenter) {
        AnimatedVisibility(note != null, enter = slideInVertically { -it } + fadeIn(), exit = slideOutVertically { -it } + fadeOut()) {
            val shown = last ?: return@AnimatedVisibility
            Row(
                Modifier
                    .shadow(12.dp, Space.card)
                    .background(if (shown.bad) colours.softDanger else colours.raised)
                    .clickable { home.forget(shown) }
                    .padding(horizontal = 18.dp, vertical = 14.dp)
                    .semantics { liveRegion = LiveRegionMode.Polite }
                    .testTag("note"),
                Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
            ) {
                val colour = if (shown.bad) colours.danger else colours.ink
                Sign(if (shown.bad) R.drawable.sign_triangle_alert else R.drawable.sign_circle_check, size = 20.dp, tint = colour)
                Text(shown.text, color = colour)
            }
        }
    }
}

/** A page with a title and a grid of things. */
@Composable
fun GridPage(
    title: String, onBack: (() -> Unit)? = null, least: Dp = 160.dp, onRefresh: (suspend () -> Unit)? = null,
    actions: @Composable RowScope.() -> Unit = {}, isList: Boolean = false, content: LazyGridScope.() -> Unit,
) = Column(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Top + WindowInsetsSides.End))) {
    val gap = Space.gap
    Row(Modifier.fillMaxWidth().heightIn(min = 56.dp).padding(start = if (onBack == null) gap else 4.dp, end = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (onBack != null) SignButton(R.drawable.sign_arrow_left, "Back", onClick = onBack)
        Text(
            title, Modifier.weight(1f).semantics { heading() }, style = if (onBack == null) Words.page else Words.section,
            maxLines = 1, overflow = TextOverflow.Ellipsis,
        )
        actions()
    }
    var isRefreshing by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val grid: @Composable () -> Unit = {
        LazyVerticalGrid(
            if (isList) GridCells.Fixed(1) else GridCells.Adaptive(least), Modifier.fillMaxSize().testTag("page"),
            contentPadding = PaddingValues(gap, 8.dp, gap, 90.dp),
            verticalArrangement = Arrangement.spacedBy(if (isList) 2.dp else gap), horizontalArrangement = Arrangement.spacedBy(gap), content = content,
        )
    }
    if (onRefresh == null || isTv) {
        grid()
    } else {
        PullToRefreshBox(isRefreshing, {
            isRefreshing = true
            scope.launch {
                onRefresh()
                isRefreshing = false
            }
        }) { grid() }
    }
}

/** Something as wide as the page. */
fun LazyGridScope.wide(key: Any? = null, content: @Composable () -> Unit) = item(key, { GridItemSpan(maxLineSpan) }) { content() }
