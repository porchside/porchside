package io.github.porchside

import android.app.Application
import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.key
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import io.github.porchside.base.Door
import io.github.porchside.base.rememberNearby
import io.github.porchside.core.Invitation
import io.github.porchside.core.isExposed
import io.github.porchside.files.Fetching
import io.github.porchside.look.Look
import io.github.porchside.look.PlainButton
import io.github.porchside.look.colours
import io.github.porchside.look.lookAtDevice
import io.github.porchside.pages.Rooms
import io.github.porchside.pages.Welcome
import kotlin.concurrent.thread
import kotlinx.coroutines.launch

class PorchsideApp : Application() {
    val door by lazy { Door(this) }

    override fun onCreate() {
        super.onCreate()
        lookAtDevice(this)
        thread { Fetching.tidy(this) }
    }
}

class MainActivity : ComponentActivity() {
    private val door get() = (application as PorchsideApp).door

    @OptIn(ExperimentalComposeUiApi::class)
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        if (savedInstanceState == null) follow(intent)
        setContent {
            Look(door.appearance) {
                // The tests find things by these names.
                Box(Modifier.fillMaxSize().background(colours.ground).semantics { testTagsAsResourceId = true }) {
                    val home = door.home
                    if (home == null) Welcome(door) else key(home) { Rooms(door, home) }
                    // Goes on when the question is gone.
                    val scope = rememberCoroutineScope()
                    val nearby = rememberNearby()
                    door.invitation?.let { invitation ->
                        Invited(invitation, { door.invitation = null }) {
                            door.invitation = null
                            scope.launch {
                                nearby.ask(invitation.address)
                                door.accept(invitation)
                            }
                        }
                    }
                }
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        follow(intent)
    }

    private fun follow(intent: Intent?) {
        // Coming back from the recent apps brings the old link again.
        if (intent == null || (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) return
        if (intent.action == Intent.ACTION_VIEW) intent.dataString?.let(door::open)
    }
}

@Composable
private fun Invited(invitation: Invitation, onClose: () -> Unit, onYes: () -> Unit) = AlertDialog(
    onClose,
    confirmButton = { PlainButton("Sign in", onClick = onYes) },
    dismissButton = { PlainButton("Cancel", onClick = onClose) },
    title = { Text("Sign in?") },
    text = {
        val warning = if (isExposed(invitation.address)) " That address isn't protected, so others on the way can read what you do." else ""
        Text("This app then uses the Porchside at ${invitation.address}.$warning")
    },
    containerColor = colours.raised,
)
