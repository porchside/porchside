package io.github.porchside.base

import android.annotation.SuppressLint
import android.content.Context
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.platform.LocalContext
import io.github.porchside.core.Problem
import kotlinx.coroutines.CompletableDeferred

/** Since Android 17, people have to allow an app to reach anything in their own network. */
class Nearby(private val context: Context) {
    internal var show: () -> Unit = {}
    internal var answer = CompletableDeferred<Unit>()

    private val isMissing
        @SuppressLint("NewApi")
        get() = Build.VERSION.SDK_INT >= 37 && context.checkSelfPermission(PERMISSION) != PackageManager.PERMISSION_GRANTED

    /** Asks if this address looks like one at home. */
    suspend fun ask(address: String) {
        if (isMissing && isAtHome(address)) ask()
    }

    /** Does something with a server, and asks only if it can't be done without. */
    suspend fun <T> reach(address: String, work: suspend () -> T): T {
        ask(address)
        return try {
            work()
        } catch (error: Problem.Unreachable) {
            // Other names may lead there too.
            if (!isMissing || isAtHome(address)) throw error
            ask()
            if (isMissing) throw error
            work()
        }
    }

    private suspend fun ask() {
        answer = CompletableDeferred()
        show()
        answer.await()
    }

    companion object {
        const val PERMISSION = "android.permission.ACCESS_LOCAL_NETWORK"

        fun isAtHome(address: String): Boolean {
            val place = address.substringAfter("://").substringBefore('/').lowercase()
            if (place.startsWith("[")) return listOf("[fc", "[fd", "[fe8").any(place::startsWith)
            val host = place.substringBefore(':')
            if (host == "localhost" || host.startsWith("127.")) return false
            val numbers = host.split('.').map { it.toIntOrNull() ?: return isNameAtHome(host) }
            if (numbers.size != 4) return false
            val (first, second) = numbers
            return first == 10 || first == 192 && second == 168 || first == 172 && second in 16..31 || first == 169 && second == 254 ||
                first == 100 && second in 64..127
        }

        private fun isNameAtHome(host: String) = '.' !in host || listOf(".local", ".lan", ".home", ".internal", ".home.arpa", ".fritz.box").any(host::endsWith)
    }
}

@Composable
fun rememberNearby(): Nearby {
    val context = LocalContext.current
    val nearby = remember { Nearby(context) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { nearby.answer.complete(Unit) }
    nearby.show = { launcher.launch(Nearby.PERMISSION) }
    return nearby
}
