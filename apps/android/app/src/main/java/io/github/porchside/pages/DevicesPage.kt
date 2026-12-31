package io.github.porchside.pages

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.Room
import io.github.porchside.base.Route
import io.github.porchside.base.shape
import io.github.porchside.base.system
import io.github.porchside.core.Device
import io.github.porchside.core.FileAccess
import io.github.porchside.core.titleMatches
import io.github.porchside.look.Action
import io.github.porchside.look.DeviceArt
import io.github.porchside.look.Field
import io.github.porchside.look.Heading
import io.github.porchside.look.Menu
import io.github.porchside.look.Muted
import io.github.porchside.look.Nothing
import io.github.porchside.look.Problem
import io.github.porchside.look.Sign
import io.github.porchside.look.SignButton
import io.github.porchside.look.Space
import io.github.porchside.look.Tile
import io.github.porchside.look.Words
import io.github.porchside.look.colours
import io.github.porchside.look.isTv

@Composable
fun DevicesPage(home: Home) {
    var words by rememberSaveable { mutableStateOf("") }
    var isAdding by remember { mutableStateOf(false) }
    val devices = home.devices
    val shown = devices.orEmpty().filter { words.isEmpty() || titleMatches("${it.name} ${it.group}", words) }
    val groups = shown.groupBy { it.group }.toList().sortedWith(compareBy({ it.first.isEmpty() }, { it.first.lowercase() }))

    GridPage("Devices", least = if (isTv) 210.dp else 156.dp, onRefresh = home::loadDevices, actions = {
        if (home.user.isAdmin) SignButton(R.drawable.sign_plus, "Add a device") { isAdding = true }
    }) {
        if (home.problem.isNotEmpty()) wide { Problem(home.problem) }
        when {
            devices == null -> wide { if (home.problem.isEmpty()) Box(Modifier.padding(40.dp), Alignment.Center) { CircularProgressIndicator() } }
            devices.isEmpty() && home.user.isAdmin -> wide {
                Nothing("No devices yet", "Add any Mac, Windows or Linux computer with SSH turned on.", "Add a device") { isAdding = true }
            }
            devices.isEmpty() -> wide {
                Nothing("No devices yet", "Nobody has shared a device with you yet. Ask the person who set this up.")
            }
            else -> {
                if (devices.size > 8) wide("find") { Field("Find a device", words, last = true) { words = it } }
                for ((group, members) in groups) {
                    if (groups.size > 1 || group.isNotEmpty()) wide("group $group") { Heading(group.ifEmpty { "Other devices" }, Modifier.padding(top = 8.dp)) }
                    items(members, { it.id }) { DeviceCard(home, it) }
                }
                if (groups.isEmpty()) wide { Muted("Nothing matches “$words”.") }
            }
        }
    }
    if (isAdding) AddDevice(home) { isAdding = false }
}

@Composable
private fun DeviceCard(home: Home, device: Device) {
    val uses = device.uses(home)
    var isOpen by remember { mutableStateOf(false) }
    val picture: @Composable () -> Unit = {
        DeviceArt(device.shape, Modifier.fillMaxWidth().background(colours.backdrop).padding(14.dp, 10.dp, 14.dp, 0.dp), device.online)
        Column(Modifier.padding(14.dp, 12.dp)) {
            Text(
                device.name, color = if (device.online) colours.ink else colours.muted, style = Words.card,
                maxLines = 2, overflow = TextOverflow.Ellipsis,
            )
            Muted(device.system, small = true)
        }
    }
    if (isTv) {
        Box {
            Tile({ home.open(Route.DevicePage(device.id)) }, Modifier.fillMaxWidth().testTag("device ${device.name}"), { isOpen = true }, spot = "device ${device.id}") { picture() }
            Menu(uses.map { use -> Action(use.title, use.sign) { use.open(home, device) } }, isOpen) { isOpen = false }
        }
        return
    }
    Column(Modifier.fillMaxWidth().clip(Space.card).background(colours.surface).border(1.dp, colours.hairline, Space.card)) {
        Column(Modifier.fillMaxWidth().clickable { home.open(Route.DevicePage(device.id)) }.testTag("device ${device.name}")) { picture() }
        if (uses.isNotEmpty()) {
            HorizontalDivider(color = colours.hairline)
            Row(Modifier.fillMaxWidth(), Arrangement.SpaceEvenly) {
                for (use in uses) {
                    Box(Modifier.weight(1f).heightIn(min = 48.dp).clickable { use.open(home, device) }, Alignment.Center) {
                        Sign(use.sign, "${use.title} on ${device.name}", 21.dp, colours.leaf)
                    }
                }
            }
        }
    }
}

/** What someone can do on a device. */
enum class Use(val title: String, @param:DrawableRes val sign: Int) {
    FILES("Files", R.drawable.sign_folder),
    SCREEN("Screen", R.drawable.sign_monitor),
    TERMINAL("Terminal", R.drawable.sign_square_terminal),
    MOVIES("Movies", R.drawable.sign_film);

    fun open(home: Home, device: Device) = when (this) {
        FILES -> home.open(Route.Files(device.id, ""))
        SCREEN -> home.open(Route.Screen(device))
        TERMINAL -> home.open(Route.Terminal(device))
        MOVIES -> home.go(Room.MOVIES)
    }
}

fun Device.uses(home: Home) = buildList {
    if (access.files != FileAccess.NOTHING) add(Use.FILES)
    if (access.screen) add(Use.SCREEN)
    if (access.terminal) add(Use.TERMINAL)
    if (home.filmsOn(this@uses) > 0) add(Use.MOVIES)
}
