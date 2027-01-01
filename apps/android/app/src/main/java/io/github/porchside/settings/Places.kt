package io.github.porchside.settings

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.unit.dp
import io.github.porchside.base.Home
import io.github.porchside.core.Asking
import io.github.porchside.core.Place
import io.github.porchside.look.Field
import io.github.porchside.look.MainButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Problem
import io.github.porchside.look.Space
import io.github.porchside.look.Squares
import io.github.porchside.look.WorkButton
import io.github.porchside.look.colours
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay

/** Everywhere someone is signed in, and how other phones and TVs get in. */
@Composable
fun Places(home: Home) {
    var places by remember { mutableStateOf<List<Place>>(emptyList()) }
    var adding by remember { mutableStateOf("") }
    val load = suspend { places = home.server.places() }
    PartFrame(home, Part.PLACES, "Everywhere you're signed in. Sign out what you don't have any more.", load, {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            MainButton("Add a phone", Modifier.weight(1f)) { adding = "phone" }
            MainButton("Add a TV", Modifier.weight(1f)) { adding = "tv" }
        }
    }) {
        items(places, { it.id }) { place ->
            val name = place.name.ifEmpty { "A browser" }
            PartCard(name, if (place.here) "This one" else if (place.usedAt > 0) "Last used ${date(place.usedAt)}" else "") {
                if (!place.here) {
                    RemoveButton(home, "Sign out $name", "Sign out $name?", "Whoever uses it has to sign in again.", "Sign out") {
                        home.server.signOutPlace(place.id)
                        load()
                    }
                }
            }
        }
    }
    val close = {
        adding = ""
        home.attempt(load)
        Unit
    }
    if (adding == "phone") AddPhone(home, close)
    if (adding == "tv") LinkTv(home, close)
}

@Composable
private fun AddPhone(home: Home, onClose: () -> Unit) = Paper("Add a phone", onClose) {
    var squares by remember { mutableStateOf<List<String>>(emptyList()) }
    var problem by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        try {
            while (true) {
                val offer = home.server.offer()
                squares = offer.squares
                delay(maxOf(20, offer.seconds.toLong() - 20) * 1000)
            }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            squares = emptyList()
            problem = home.wordsFor(error)
        }
    }
    Muted("Open the camera on the phone or tablet, and point it at this picture. It is signed in as you then.")
    Problem(problem)
    if (squares.isNotEmpty()) {
        Squares(squares, Modifier.widthIn(max = 340.dp).fillMaxWidth().align(Alignment.CenterHorizontally))
        Muted("Don't show this to anyone else. It works once, and for five minutes.", small = true)
    }
    MainButton("Done", onClick = onClose)
}

@Composable
private fun LinkTv(home: Home, onClose: () -> Unit) = Paper("Add a TV", onClose) {
    var code by remember { mutableStateOf("") }
    var found by remember { mutableStateOf<Asking?>(null) }
    var done by remember { mutableStateOf("") }
    val asking = found
    if (done.isNotEmpty()) {
        Text(done, Modifier.testTag("linked"))
        MainButton("Done", onClick = onClose)
    } else if (asking != null) {
        Text("Sign in “${asking.name}” as you? It can then use everything that you can use here.")
        Text(
            "Only say yes if you see ${code.uppercase()} on your own screen right now. If someone sent you this code, say no.",
            Modifier.fillMaxWidth().background(colours.softLeaf, Space.small).padding(Space.inset),
        )
        if (!asking.near) Muted("It isn't in the same network as you. It asks from ${asking.address}.")
        WorkButton(home, "Yes, sign it in") {
            home.server.answerCode(code, true)
            done = "${asking.name} is signed in now."
        }
        PlainButton("No", Modifier.fillMaxWidth()) {
            home.attempt {
                home.server.answerCode(code, false)
                done = "It stays signed out."
            }
        }
    } else {
        Muted("Open Porchside on the TV. It shows a code with six letters and numbers.")
        Field("Code", code, hint = "Such as ABC-123", tag = "tv code", last = true) { code = it }
        WorkButton(home, "Next", enabled = code.length >= 6) { found = home.server.lookAtCode(code) }
    }
}
