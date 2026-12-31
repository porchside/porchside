package io.github.porchside.base

import android.app.Application
import android.content.Context
import android.os.Build
import android.provider.Settings
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.edit
import io.github.porchside.core.Invitation
import io.github.porchside.core.Problem
import io.github.porchside.core.Server
import io.github.porchside.core.User
import io.github.porchside.core.readInvitation
import io.github.porchside.files.Fetching
import io.github.porchside.look.Pictures
import kotlin.concurrent.thread
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

/** Whether someone is signed in, and how they get in. */
class Door(private val app: Application) {
    val settings = app.getSharedPreferences("porchside", Context.MODE_PRIVATE)!!
    private val vault = Vault(settings)

    var home by mutableStateOf<Home?>(null)
        private set

    /** Someone opened a link that signs in, and hasn't said yes to it. */
    var invitation by mutableStateOf<Invitation?>(null)

    /** Why someone has to sign in again. */
    var reason by mutableStateOf("")

    var appearance by mutableStateOf(settings.getString("appearance", "automatic")!!)
        private set

    /** The last address, so that nobody has to type it again. */
    val lastAddress get() = settings.getString("address", "")!!

    init {
        val session = vault.read()
        val user = lastUser()
        if (session != null && user != null && lastAddress.isNotEmpty()) {
            home = Home(app, Server(lastAddress, session, Connection), user, this)
        }
    }

    fun enter(server: Server, user: User) {
        val sealed = server.session()?.let(vault::seal)
        // All at once, so that a session never goes to another server.
        settings.edit {
            putString(Vault.NAME, sealed)
            putString("address", server.address())
            putLong("user.id", user.id)
            putString("user.name", user.name)
            putBoolean("user.admin", user.isAdmin)
        }
        reason = ""
        clear()
        home = Home(app, server, user, this)
    }

    fun leave(reason: String = "") {
        if (home == null) return
        this.reason = reason
        settings.edit {
            remove(Vault.NAME)
            remove("user.name")
        }
        clear()
        home = null
    }

    /** The next person may not be allowed to see what this one did. */
    private fun clear() {
        home?.close()
        Pictures.forget()
        thread { Fetching.tidy(app) }
    }

    fun open(link: String) {
        invitation = readInvitation(link)
    }

    suspend fun accept(invitation: Invitation) {
        val server = Server(invitation.address, null, Connection)
        try {
            val user = server.accept(invitation.secret, deviceName)
            // Whoever was here before is signed out for good.
            val before = home?.server
            enter(server, user)
            if (before != null) home?.scope?.launch { quietly { before.signOut() } }
        } catch (error: Exception) {
            if (error is CancellationException) throw error
            home?.say(error.words, bad = true) ?: run { reason = error.words }
        }
    }

    fun choose(appearance: String) {
        this.appearance = appearance
        settings.edit { putString("appearance", appearance) }
    }

    /** Remembered so that the app also opens while the server can't be reached. */
    private fun lastUser(): User? {
        val name = settings.getString("user.name", null) ?: return null
        return User(settings.getLong("user.id", 0), name, settings.getBoolean("user.admin", false))
    }

    /** What this device is called in the list of phones and TVs. */
    val deviceName: String
        get() = Settings.Global.getString(app.contentResolver, Settings.Global.DEVICE_NAME)?.takeIf { it.isNotBlank() } ?: Build.MODEL
}

/** What to tell someone about an error. */
val Throwable.words: String
    get() = when (this) {
        is Problem.Unreachable -> reason
        is Problem.SignedOut -> reason
        is Problem.Refused -> reason
        else -> message ?: "Something went wrong."
    }

/** Whether the server got it and said no, and not just that nobody answered. */
val Throwable.isRefusal: Boolean
    get() = this is Problem.Refused
