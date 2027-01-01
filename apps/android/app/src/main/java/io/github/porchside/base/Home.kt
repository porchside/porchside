package io.github.porchside.base

import android.app.Application
import android.util.LruCache
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.porchside.core.Device
import io.github.porchside.core.FileAccess
import io.github.porchside.core.FileKind
import io.github.porchside.core.Listing
import io.github.porchside.core.Problem
import io.github.porchside.core.Server
import io.github.porchside.core.Shelf
import io.github.porchside.core.Title
import io.github.porchside.core.User
import io.github.porchside.core.deviceShape
import io.github.porchside.core.shelve
import io.github.porchside.core.systemName
import io.github.porchside.files.Transfers
import io.github.porchside.settings.Part
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch

enum class Room { DEVICES, MOVIES, SETTINGS }

/** The pages that lie on top of each other. */
sealed interface Route {
    data class DevicePage(val id: Long) : Route
    data class Files(val device: Long, val path: String) : Route
    data class Show(val title: String) : Route
    data class Settings(val part: Part) : Route
    data object Licences : Route

    // These fill the whole screen.
    data class File(val name: String, val address: String, val kind: FileKind) : Route
    data class Film(val id: Long) : Route
    data class Screen(val device: Device) : Route
    data class Terminal(val device: Device) : Route

    val isWhole get() = this is File || this is Film || this is Screen || this is Terminal
}

class Note(val text: String, val bad: Boolean)

/** Does something that may fail without anyone having to know. */
inline fun quietly(work: () -> Unit) {
    try {
        work()
    } catch (error: Exception) {
        if (error is CancellationException) throw error
    }
}

/** Where someone is signed in, and what the pages have in common. */
class Home(val app: Application, val server: Server, user: User, private val door: Door) {
    val scope: CoroutineScope = MainScope()
    var user by mutableStateOf(user)
        private set
    var version by mutableStateOf("")
        private set
    var devices by mutableStateOf<List<Device>?>(null)
        private set
    var shelf by mutableStateOf<Shelf?>(null)
        private set
    var problem by mutableStateOf("")
        private set
    var note by mutableStateOf<Note?>(null)
        private set
    val transfers = Transfers(app, this)

    /** The folders that were open last, so that coming back to one doesn't lose the place. */
    val folders = LruCache<String, Listing>(30)

    // Where someone is

    var room by mutableStateOf(Room.DEVICES)
        private set
    private val paths = Room.entries.associateWith { mutableStateListOf<Route>() }
    val path: List<Route> get() = paths.getValue(room)

    fun open(route: Route) {
        paths.getValue(room) += route
    }

    fun back() {
        paths.getValue(room).removeLastOrNull()
    }

    fun go(to: Room) {
        // A second press on the same one goes to its start, as in other apps.
        if (to == room) paths.getValue(to).clear()
        room = to
    }

    // Loading

    /** Whether the sign-in still works, and what the server is. */
    suspend fun greet() {
        val status = try {
            server.status()
        } catch (_: Problem) {
            return
        }
        version = status.version
        user = status.user ?: return door.leave("Sign in again to go on.")
    }

    suspend fun loadDevices() = load { devices = server.devices() }

    suspend fun loadFilms() = load { shelf = shelve(server.media()) }

    private suspend fun load(work: suspend () -> Unit) {
        problem = try {
            work()
            ""
        } catch (error: Problem) {
            wordsFor(error)
        }
    }

    fun device(id: Long) = devices?.find { it.id == id }

    /** How many films and shows are on a device. */
    fun filmsOn(device: Device): Int {
        val shelf = shelf ?: return 0
        val isHere = { title: Title -> title.copies.any { it.deviceId == device.id } }
        return shelf.films.count(isHere) + shelf.shows.count { show -> show.seasons.any { it.episodes.any(isHere) } }
    }

    // What everyone needs to know

    /** What to tell someone about an error. It also notices if they have to sign in again. */
    fun wordsFor(error: Throwable): String {
        if (error is Problem.SignedOut) door.leave(error.words)
        return error.words
    }

    fun say(text: String, bad: Boolean = false) {
        note = Note(text, bad)
    }

    fun forget(note: Note) {
        if (this.note === note) this.note = null
    }

    /** Does something, and says if it didn't work. */
    fun attempt(work: suspend () -> Unit) = scope.launch { trying(work) }

    suspend fun trying(work: suspend () -> Unit): Boolean = try {
        work()
        true
    } catch (error: Exception) {
        if (error is CancellationException) throw error
        say(wordsFor(error), bad = true)
        false
    }

    fun signOut() {
        scope.launch {
            quietly { server.signOut() }
            door.leave()
        }
    }

    fun close() = scope.cancel()
}

val Device.shape get() = deviceShape(icon, os)
val Device.system get() = systemName(os) + if (online) "" else ", off"

/** Whether someone may send something there. */
val Device.takesFiles get() = access.files == FileAccess.WRITE
