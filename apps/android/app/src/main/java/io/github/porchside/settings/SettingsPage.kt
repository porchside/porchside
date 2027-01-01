package io.github.porchside.settings

import androidx.annotation.DrawableRes
import androidx.compose.foundation.background
import androidx.compose.foundation.focusable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.grid.LazyGridScope
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.porchside.R
import io.github.porchside.base.Door
import io.github.porchside.base.Home
import io.github.porchside.base.Route
import io.github.porchside.core.Network
import io.github.porchside.core.Token
import io.github.porchside.core.User
import io.github.porchside.look.Card
import io.github.porchside.look.Choose
import io.github.porchside.look.Command
import io.github.porchside.look.Confirm
import io.github.porchside.look.Field
import io.github.porchside.look.Heading
import io.github.porchside.look.MainButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Sign
import io.github.porchside.look.SignButton
import io.github.porchside.look.Tile
import io.github.porchside.look.Toggle
import io.github.porchside.look.Words
import io.github.porchside.look.WorkButton
import io.github.porchside.look.colours
import io.github.porchside.look.isTv
import io.github.porchside.pages.GridPage
import io.github.porchside.pages.JoinNetwork
import io.github.porchside.pages.wide
import java.text.DateFormat
import java.util.Date
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

enum class Part(val title: String, @param:DrawableRes val sign: Int) {
    YOU("You", R.drawable.sign_circle_user_round),
    PLACES("Phones and TVs", R.drawable.sign_smartphone),
    PEOPLE("People", R.drawable.sign_users),
    LIBRARIES("Movies", R.drawable.sign_film),
    NETWORK("Network", R.drawable.sign_network),
    ASSISTANT("AI assistant", R.drawable.sign_bot),
}

@Composable
fun SettingsPage(home: Home) {
    var hasNetwork by remember { mutableStateOf(false) }
    LaunchedEffect(Unit) { if (home.user.isAdmin) hasNetwork = runCatching { home.server.network() }.getOrNull()?.enabled == true }
    val parts = Part.entries.filter {
        when (it) {
            Part.PEOPLE, Part.LIBRARIES -> home.user.isAdmin
            Part.NETWORK -> hasNetwork
            else -> true
        }
    }
    GridPage("Settings") {
        items(parts, { it.name }) { part ->
            Tile({ home.open(Route.Settings(part)) }, Modifier.fillMaxWidth().testTag("settings ${part.title}"), spot = part.name) {
                Column(Modifier.padding(20.dp), Arrangement.spacedBy(16.dp)) {
                    Sign(part.sign, size = 30.dp, tint = colours.leaf)
                    Text(part.title, style = Words.card)
                }
            }
        }
        wide("where") {
            Column(Modifier.padding(top = 12.dp)) {
                Muted("${home.user.name} at ${home.server.address()}")
                Muted("Porchside ${home.version}", small = true)
                PlainButton("What it is made with", Modifier.testTag("licences")) { home.open(Route.Licences) }
            }
        }
    }
}

@Composable
fun PartPage(door: Door, home: Home, part: Part) = when (part) {
    Part.YOU -> You(door, home)
    Part.PLACES -> Places(home)
    Part.PEOPLE -> People(home)
    Part.LIBRARIES -> Libraries(home)
    Part.NETWORK -> NetworkPart(home)
    Part.ASSISTANT -> Assistant(home)
}

/** A page of the settings: a few words, a button and a grid of cards. */
@Composable
fun PartFrame(
    home: Home, part: Part, text: String, load: suspend () -> Unit, actions: @Composable () -> Unit = {}, content: LazyGridScope.() -> Unit,
) {
    LaunchedEffect(Unit) { home.trying(load) }
    GridPage(part.title, home::back, 300.dp, { home.trying(load) }) {
        wide("about") {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                if (text.isNotEmpty()) Muted(text)
                actions()
            }
        }
        content()
    }
}

/** Something in the settings, and what can be done with it. */
@Composable
fun PartCard(name: String, about: String, mark: String = "", actions: @Composable () -> Unit = {}) = Card {
    Row(Modifier.fillMaxWidth(), Arrangement.spacedBy(14.dp), Alignment.CenterVertically) {
        if (mark.isNotEmpty()) Box(Modifier.size(46.dp).background(colours.softLeaf, CircleShape), Alignment.Center) { Text(mark, color = colours.leaf, style = Words.section) }
        Column(Modifier.weight(1f)) {
            Text(name, style = Words.card)
            if (about.isNotEmpty()) Muted(about, small = true)
        }
        actions()
    }
}

/** Removes something, after asking. */
@Composable
fun RemoveButton(home: Home, name: String, question: String, text: String, action: String = "Remove", work: suspend () -> Unit) {
    var isAsking by remember { mutableStateOf(false) }
    SignButton(R.drawable.sign_trash_2, name, colours.muted) { isAsking = true }
    if (isAsking) Confirm(question, text, action, { isAsking = false }) { home.attempt(work) }
}

fun date(seconds: Long): String = DateFormat.getDateInstance(DateFormat.MEDIUM).format(Date(seconds * 1000))

@Composable
private fun You(door: Door, home: Home) {
    var current by remember { mutableStateOf("") }
    var next by remember { mutableStateOf("") }
    var isReplacing by remember { mutableStateOf(false) }
    PartFrame(home, Part.YOU, "", {}) {
        item {
            Card {
                Heading("Appearance")
                Choose(listOf("automatic" to "Automatic", "light" to "Light", "dark" to "Dark"), door.appearance) { door.choose(it) }
            }
        }
        item {
            Card {
                Heading("Change your password")
                Field("Current password", current, secret = true) { current = it }
                Field(
                    "New password", next, secret = true, last = true,
                    hint = "At least 10 characters. Your other browsers are signed out, and your assistants are disconnected.",
                ) { next = it }
                WorkButton(home, "Change password", enabled = current.isNotEmpty() && next.isNotEmpty()) {
                    home.server.changePassword(current, next)
                    current = ""
                    next = ""
                    home.say("Your password was changed")
                }
            }
        }
        if (home.user.isAdmin) {
            item {
                Card {
                    Heading("Porchside's key")
                    Muted("Porchside signs in to every device with its own key, which is also in your backups. If someone else may have seen a backup, replace it.")
                    PlainButton("Replace the key", sign = R.drawable.sign_key_round) { isReplacing = true }
                }
            }
        }
        item {
            Card {
                Heading("Porchside ${home.version}")
                Muted("${home.user.name} at ${home.server.address()}")
                PlainButton("Sign out", Modifier.testTag("sign out"), sign = R.drawable.sign_log_out, onClick = home::signOut)
            }
        }
    }
    if (isReplacing) {
        Confirm(
            "Replace Porchside's key?", "Every device has to be on. Each gets the new key, and the old one stops working everywhere.", "Replace it",
            { isReplacing = false },
        ) {
            home.attempt {
                val left = home.server.replaceKey().oldKeyLeftOn
                if (left.isEmpty()) {
                    home.say("Every device has the new key")
                } else {
                    home.say("The new key works, but the old one couldn't be removed from ${left.joinToString()}.", bad = true)
                }
            }
        }
    }
}

/** What others made, with the licences that say it may be used here. */
@Composable
fun Licences(home: Home) {
    val assets = LocalContext.current.assets
    var parts by remember { mutableStateOf<List<String>>(emptyList()) }
    LaunchedEffect(Unit) {
        parts = withContext(Dispatchers.IO) { assets.open("licences.txt").use { it.readBytes().decodeToString() }.split('\u000C') }
    }
    GridPage("What it is made with", home::back, isList = true) {
        items(parts) { part ->
            // The names come first, and then the licence that they share.
            Column(if (isTv) Modifier.focusable() else Modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(part.substringBefore("\n\n"), fontWeight = FontWeight.SemiBold)
                Text(part.substringAfter("\n\n", ""), color = colours.muted, style = Words.code)
            }
        }
    }
}

@Composable
private fun People(home: Home) {
    var people by remember { mutableStateOf<List<User>>(emptyList()) }
    var isAdding by remember { mutableStateOf(false) }
    val load = suspend { people = home.server.people() }
    PartFrame(home, Part.PEOPLE, "Each person has their own account. Choose what they can use from a device's page.", load, {
        MainButton("Add someone") { isAdding = true }
    }) {
        items(people, { it.id }) { one ->
            val isMe = one.id == home.user.id
            PartCard(one.name, (if (one.isAdmin) "Admin" else "Member") + (if (isMe) ", you" else ""), one.name.take(1).uppercase()) {
                if (!isMe) {
                    RemoveButton(
                        home, "Remove ${one.name}", "Remove ${one.name}?", "They are signed out everywhere and lose their access and watching history.",
                    ) {
                        home.server.removePerson(one.id)
                        load()
                    }
                }
            }
        }
    }
    if (isAdding) {
        Paper("Add someone", { isAdding = false }) {
            var name by remember { mutableStateOf("") }
            var password by remember { mutableStateOf("") }
            var isAdmin by remember { mutableStateOf(false) }
            Field("Name", name, tag = "person name") { name = it }
            Field(
                "First password", password, tag = "first password", last = true,
                hint = "At least 10 characters. Tell them, and they can change it in Settings.",
            ) { password = it }
            Toggle("Admin: can use every device and change everything", isAdmin) { isAdmin = it }
            WorkButton(home, "Add", enabled = name.isNotEmpty() && password.isNotEmpty()) {
                home.server.addPerson(name, password, isAdmin)
                load()
                // Last, because this stops what the form is doing.
                isAdding = false
            }
        }
    }
}

@Composable
private fun NetworkPart(home: Home) {
    var network by remember { mutableStateOf<Network?>(null) }
    var isJoining by remember { mutableStateOf(false) }
    val load = suspend { network = home.server.network() }
    PartFrame(home, Part.NETWORK, network?.let { "Computers and phones on your private network at ${it.address}." } ?: "", load, {
        MainButton("Connect a computer") { isJoining = true }
    }) {
        items(network?.nodes.orEmpty()) { node ->
            PartCard(node.name, node.address) {
                Sign(R.drawable.sign_lightbulb, if (node.online) "On" else "Off", 22.dp, if (node.online) colours.lamp else colours.muted)
            }
        }
    }
    if (isJoining) {
        JoinNetwork(home) {
            isJoining = false
            home.attempt(load)
        }
    }
}

@Composable
private fun Assistant(home: Home) {
    var tokens by remember { mutableStateOf<List<Token>>(emptyList()) }
    var isAdding by remember { mutableStateOf(false) }
    val load = suspend { tokens = home.server.tokens() }
    val text = "Lets an assistant such as Claude look at your devices, files and movies. It can only read, and only what you can open yourself. " +
        "What it reads is sent to the company that runs the assistant."
    PartFrame(home, Part.ASSISTANT, text, load, { MainButton("Connect one") { isAdding = true } }) {
        items(tokens, { it.id }) { one ->
            PartCard(one.name, one.usedAt?.let { "Last used ${date(it)}" } ?: "Not used yet") {
                RemoveButton(home, "Remove ${one.name}", "Disconnect ${one.name}?", "It can't use Porchside any more.") {
                    home.server.removeToken(one.id)
                    load()
                }
            }
        }
    }
    if (isAdding) {
        Paper("Connect an assistant", { isAdding = false }) {
            var name by remember { mutableStateOf("") }
            var token by remember { mutableStateOf("") }
            val address = home.server.address() + "/mcp"
            if (token.isEmpty()) {
                Field("Name", name, hint = "Such as Claude on my laptop", last = true) { name = it }
                WorkButton(home, "Create a token", enabled = name.isNotEmpty()) {
                    token = home.server.addToken(name)
                    load()
                }
            } else {
                Text("Copy this now. The token is only shown once.")
                Text("For Claude Code", style = Words.card)
                Command("claude mcp add --transport http porchside $address --header \"Authorization: Bearer $token\"")
                Text("For other apps, the address", style = Words.card)
                Command(address)
                Text("And the token", style = Words.card)
                Command(token)
                MainButton("Done") { isAdding = false }
            }
        }
    }
}
