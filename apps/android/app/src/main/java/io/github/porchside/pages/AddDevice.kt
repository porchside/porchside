package io.github.porchside.pages

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.shape
import io.github.porchside.core.Device
import io.github.porchside.core.Identity
import io.github.porchside.core.Network
import io.github.porchside.core.NetworkKey
import io.github.porchside.core.NewDevice
import io.github.porchside.look.Choose
import io.github.porchside.look.Command
import io.github.porchside.look.Field
import io.github.porchside.look.MainButton
import io.github.porchside.look.Muted
import io.github.porchside.look.Paper
import io.github.porchside.look.PlainButton
import io.github.porchside.look.Problem
import io.github.porchside.look.Sign
import io.github.porchside.look.Space
import io.github.porchside.look.Tile
import io.github.porchside.look.Toggle
import io.github.porchside.look.Words
import io.github.porchside.look.WorkButton
import io.github.porchside.look.colours
import kotlinx.coroutines.CancellationException

/** Three steps: where it is, who to sign in as, and what to call it. */
@Composable
fun AddDevice(home: Home, onClose: () -> Unit) = Paper("Add a device", onClose) {
    var network by remember { mutableStateOf<Network?>(null) }
    var host by remember { mutableStateOf("") }
    var port by remember { mutableStateOf("22") }
    var identity by remember { mutableStateOf<Identity?>(null) }
    var added by remember { mutableStateOf<Device?>(null) }
    var looks by remember { mutableStateOf(Looks("", "server", "")) }
    var isJoining by remember { mutableStateOf(false) }
    LaunchedEffect(isJoining) {
        network = try {
            home.server.network()
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            null
        }
    }

    val device = added
    val found = identity
    when {
        device != null -> {
            Text("It's connected. What should it be called?")
            LooksForm(looks) { looks = it }
            WorkButton(home, "Save", enabled = looks.name.isNotEmpty()) {
                home.server.editDevice(device.id, looks.name, looks.icon, looks.group)
                home.loadDevices()
                onClose()
            }
        }
        found != null -> SignInThere(home, found, onBack = { identity = null }) { username, password ->
            val name = looks.name.ifEmpty { host }
            val new = home.server.addDevice(NewDevice(name, host, port.toUShortOrNull() ?: 22u, username, found.fingerprint, password))
            looks = looks.copy(name = name, icon = new.shape)
            added = new
            home.loadDevices()
        }
        else -> {
            Muted("Any Mac, Windows or Linux computer with SSH turned on.")
            network?.takeIf { it.enabled }?.let { network ->
                for (node in network.nodes) {
                    Tile({
                        host = node.address
                        port = "22"
                        looks = looks.copy(name = node.name)
                        home.attempt { identity = home.server.lookAtHost(node.address, 22u) }
                    }, Modifier.fillMaxWidth(), enabled = node.online, shape = Space.small) {
                        Row(Modifier.padding(14.dp), Arrangement.spacedBy(12.dp), Alignment.CenterVertically) {
                            Sign(R.drawable.sign_lightbulb, size = 20.dp, tint = if (node.online) colours.lamp else colours.muted)
                            Column {
                                Text(node.name, style = Words.card)
                                Muted(node.address, small = true)
                            }
                        }
                    }
                }
                PlainButton("Connect a computer", sign = R.drawable.sign_plus) { isJoining = true }
            }
            Field(
                if (network?.enabled == true) "Or type its address" else "Address of the device", host,
                hint = "Such as 100.64.0.5 or studio.local", tag = "host", type = KeyboardType.Uri,
            ) { host = it }
            Field("Port", port, type = KeyboardType.Number, last = true) { port = it }
            WorkButton(home, "Find it", "Looking for it…", host.isNotEmpty()) { identity = home.server.lookAtHost(host, port.toUShortOrNull() ?: 22u) }
            HowToTurnOnSsh()
        }
    }
    if (isJoining) JoinNetwork(home) { isJoining = false }
}

@Composable
private fun SignInThere(home: Home, identity: Identity, onBack: () -> Unit, onSignIn: suspend (String, String) -> Unit) {
    var username by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    var hasKey by remember { mutableStateOf(false) }
    Text("Found it. Sign in with the name and password you use on that device.")
    Muted("Its identity is ${identity.fingerprint}, and Porchside will refuse to connect if that ever changes.", small = true)
    Field("User name on the device", username, tag = "username") { username = it }
    if (hasKey) {
        Text("Add this line to ~/.ssh/authorized_keys on the device")
        Command(identity.publicKey)
    } else {
        Field(
            "Password on the device", password, hint = "Used once to let Porchside in with its own key. It isn't saved.",
            secret = true, tag = "device password", last = true,
        ) { password = it }
    }
    Toggle("I'd rather add Porchside's key myself", hasKey) { hasKey = it }
    WorkButton(home, "Sign in", "Signing in…", username.isNotEmpty() && (hasKey || password.isNotEmpty())) {
        onSignIn(username, if (hasKey) "" else password)
    }
    PlainButton("Back", onClick = onBack)
}

@Composable
private fun HowToTurnOnSsh() {
    var isOpen by remember { mutableStateOf(false) }
    PlainButton("How do I turn on SSH on that device?") { isOpen = !isOpen }
    if (!isOpen) return
    Text("Mac: open System Settings, General, Sharing, and turn on Remote Login.")
    Text("Windows: open PowerShell as an administrator and run:")
    Command("Add-WindowsCapability -Online -Name OpenSSH.Server~~~~0.0.1.0; Set-Service sshd -StartupType Automatic; Start-Service sshd")
    Text("Ubuntu, Debian and Raspberry Pi: run:")
    Command("sudo apt install openssh-server")
    Text("Fedora and similar: run:")
    Command("sudo systemctl enable --now sshd")
}

/** How another computer gets into the private network. */
@Composable
fun JoinNetwork(home: Home, onClose: () -> Unit) = Paper("Connect a computer", onClose) {
    var system by remember { mutableStateOf("Linux") }
    var key by remember { mutableStateOf<NetworkKey?>(null) }
    var problem by remember { mutableStateOf("") }
    LaunchedEffect(Unit) {
        try {
            key = home.server.networkKey()
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            problem = home.wordsFor(error)
        }
    }
    Text("On the computer you want to add, do these two steps. It then appears here.")
    Choose(listOf("Linux", "Mac", "Windows").map { it to it }, system) { system = it }
    Text("1. Install the Tailscale app", style = Words.card)
    Command(
        when (system) {
            "Mac" -> "brew install --cask tailscale-app"
            "Windows" -> "winget install Tailscale.Tailscale"
            else -> "curl -fsSL https://tailscale.com/install.sh | sh"
        },
    )
    Muted("You don't need a Tailscale account.", small = true)
    Text("2. Connect it to your network" + if (system == "Windows") ", in PowerShell as an administrator" else "", style = Words.card)
    Problem(problem)
    key?.let { Command("${if (system == "Linux") "sudo " else ""}tailscale up --login-server ${it.address} --auth-key ${it.key}") }
    Muted("This works for one computer, within the next hour. Don't share it.", small = true)
    MainButton("I've done this", onClick = onClose)
}
