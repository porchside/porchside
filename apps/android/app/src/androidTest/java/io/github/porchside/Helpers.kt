package io.github.porchside

import android.content.Intent
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Rect
import android.net.Uri
import android.os.SystemClock
import android.view.KeyEvent
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import androidx.test.uiautomator.StaleObjectException
import androidx.test.uiautomator.UiDevice
import androidx.test.uiautomator.UiObject2
import androidx.test.uiautomator.Until
import java.io.File
import java.util.regex.Pattern
import kotlin.math.abs
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import org.junit.Rule
import org.junit.rules.TestWatcher
import org.junit.runner.Description

const val UP = KeyEvent.KEYCODE_DPAD_UP
const val DOWN = KeyEvent.KEYCODE_DPAD_DOWN
const val LEFT = KeyEvent.KEYCODE_DPAD_LEFT
const val RIGHT = KeyEvent.KEYCODE_DPAD_RIGHT
const val BACK = KeyEvent.KEYCODE_BACK

/** Uses the app with a real server, from e2e/phone-server.sh. */
abstract class AppTests {
    private val values = InstrumentationRegistry.getArguments()
    protected val address = values.getString("address")!!
    protected val password = values.getString("password")!!
    protected val screenPassword = values.getString("screenPassword")!!
    protected val isTv = InstrumentationRegistry.getInstrumentation().targetContext.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
    protected val phone: UiDevice = UiDevice.getInstance(InstrumentationRegistry.getInstrumentation())

    // Pictures

    protected val pictures = InstrumentationRegistry.getInstrumentation().targetContext.getExternalFilesDir("pictures")!!

    fun picture(name: String) {
        phone.waitForIdle(1_000)
        phone.takeScreenshot(File(pictures, "$name.png"))
    }

    @get:Rule
    val onProblem = object : TestWatcher() {
        override fun failed(e: Throwable, description: Description) {
            picture("problem in ${description.methodName}")
            phone.dumpWindowHierarchy(File(pictures, "problem in ${description.methodName}.xml"))
        }
    }

    // Finding things

    fun openApp(with: String = address) {
        val context = InstrumentationRegistry.getInstrumentation().targetContext
        // What someone typed last is suggested again, so that a TV needs no typing.
        context.getSharedPreferences("porchside", 0).let { if (it.getString("address", "").isNullOrEmpty()) it.edit().putString("address", with).commit() }
        context.startActivity(Intent(context, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK))
        see(By.pkg(context.packageName))
    }

    /** Opens the app where someone is signed in, no matter what the tests before this one did. */
    fun openHome(owner: String = "Alex", device: String = "Attic") {
        openApp()
        repeat(6) {
            if (phone.wait(Until.hasObject(tag("device $device")), 6_000)) return
            if (phone.hasObject(tag("address"))) {
                openLink(owner)
                see(tag("device $device"), 60)
                return
            }
            // It opens where someone was.
            phone.findObject(By.text("Close the screen"))?.click() ?: phone.pressBack()
        }
        throw AssertionError("There is no way to the devices")
    }

    /** As if the phone's camera had read the picture on another screen. */
    fun openLink(owner: String) {
        ask("login", mapOf("name" to owner, "password" to password))
        val offer = ask("pair/offer", mapOf("address" to address))
        val link = Uri.Builder().scheme("porchside").authority("pair").appendQueryParameter("server", address)
            .appendQueryParameter("secret", offer.getString("secret")).build()
        InstrumentationRegistry.getInstrumentation().targetContext.startActivity(Intent(Intent.ACTION_VIEW, link).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        tap(By.text("Sign in"))
    }

    fun tag(name: String): BySelector = By.res(name)

    fun see(what: BySelector, seconds: Long = 30): UiObject2 =
        phone.wait(Until.findObject(what), seconds * 1000) ?: throw AssertionError("$what isn't there")

    fun gone(what: BySelector) {
        if (!phone.wait(Until.gone(what), 20_000)) throw AssertionError("$what is still there")
    }

    fun tap(what: BySelector) = again { see(what).click() }

    fun hold(what: BySelector) = again { see(what).longClick() }

    private val doneKey = By.res("com.google.android.inputmethod.latin:id/key_pos_ime_action")

    fun type(text: String, into: String) {
        tap(tag(into))
        // The very first time, the keyboard takes a while, and needs a second tap.
        if (!phone.wait(Until.hasObject(doneKey), 8_000)) tap(tag(into))
        again { see(tag(into)).text = text }
    }

    /** The key at the lower right of the keyboard on the screen. */
    fun done() {
        // A TV's keyboard only listens to the remote.
        if (isTv) choose(doneKey, By.focused(true).pkg("com.google.android.inputmethod.latin")) else tap(doneKey)
    }

    /** Things move while pages open. */
    private fun again(work: () -> Unit) {
        repeat(3) {
            try {
                return work()
            } catch (_: StaleObjectException) {
                SystemClock.sleep(400)
            }
        }
        work()
    }

    /** Types like a keyboard that is connected to the phone. */
    fun keys(text: String) {
        InstrumentationRegistry.getInstrumentation().sendStringSync(text)
    }

    /** It is there before, but black and without an answer to anything. */
    fun untilTheScreenIsOpen() = until("the screen is open", 60) {
        phone.hasObject(tag("screen")) && !phone.hasObject(tag("screen password")) && !phone.hasObject(By.textStartsWith("Opening the screen"))
    }

    fun until(what: String, seconds: Int = 40, isTrue: () -> Boolean) {
        val end = SystemClock.uptimeMillis() + seconds * 1000
        while (SystemClock.uptimeMillis() < end) {
            if (runCatching(isTrue).getOrDefault(false)) return
            SystemClock.sleep(300)
        }
        throw AssertionError("Not within $seconds seconds: $what")
    }

    // The server

    private var cookie = ""

    /** Asks the server for something, as the owner does in a browser. */
    fun ask(path: String, form: Map<String, Any>): JSONObject {
        val body = JSONObject(form).toString().toRequestBody("application/json".toMediaType())
        val request = Request.Builder().url("$address/api/$path").header("Cookie", cookie).post(body).build()
        OkHttpClient().newCall(request).execute().use { answer ->
            check(answer.isSuccessful) { "$path: ${answer.code}" }
            answer.headers("Set-Cookie").firstOrNull()?.let { cookie = it.substringBefore(';') }
            return runCatching { JSONObject(answer.body.string()) }.getOrDefault(JSONObject())
        }
    }

    // Films

    private val said get() = phone.findObject(By.text(Pattern.compile("This is second .*")))?.text?.substringAfterLast(' ')?.toDoubleOrNull()

    /** The second that is on the screen, from the white line that goes from left to right in the test's films. */
    private fun shown(): Double? {
        val hard = InstrumentationRegistry.getInstrumentation().uiAutomation.takeScreenshot() ?: return null
        val picture = hard.copy(Bitmap.Config.ARGB_8888, false)
        val film = minOf(picture.width.toDouble(), picture.height * 16 / 9.0)
        val left = (picture.width - film) / 2
        // Well above the middle, where no button and no subtitle is.
        val rows = listOf(0.2, 0.25, 0.3).map { (picture.height / 2 - film * 9 / 16 * it).toInt() }
        val isWhite = { x: Int, y: Int -> picture.getPixel(x, y).let { (it shr 16 and 255) > 235 && (it shr 8 and 255) > 235 && (it and 255) > 235 } }
        val columns = (0 until picture.width).filter { x -> rows.all { isWhite(x, it) } }
        if (columns.isEmpty() || columns.last() - columns.first() > film / 40) return null
        return ((columns.first() + columns.last()) / 2.0 - left) / film * 60
    }

    /** Checks that a film goes on, and that its picture and subtitles belong together. */
    fun watch(from: Double) {
        var isAgain = false
        until("the film is after second $from", 60) {
            val now = said ?: 0.0
            isAgain = from > 10 && now > 0 && now < 2.5
            now > from || isAgain
        }
        if (isAgain) throw AssertionError("The film began again")
        var last = ""
        repeat(8) {
            val (shown, said) = shown() to said
            if (shown != null && said != null && abs(shown - said) < 2.5) return
            last = if (shown == null || said == null) "The line can't be found in the picture" else "The picture is at $shown, and the subtitles are at $said"
            SystemClock.sleep(700)
        }
        throw AssertionError(last)
    }

    /** The buttons of the player go away by themselves, and come back when someone touches the film. */
    fun tapInFilm(name: String) {
        repeat(8) {
            val button = phone.findObject(By.desc(name))
            if (button != null && runCatching { button.click() }.isSuccess) return
            phone.click(phone.displayWidth / 2, phone.displayHeight / 4)
            phone.wait(Until.hasObject(By.desc(name)), 1_500)
        }
        throw AssertionError("The film has no \"$name\"")
    }

    // Remotes

    fun press(key: Int, times: Int = 1) = repeat(times) {
        phone.pressKeyCode(key)
        SystemClock.sleep(150)
    }

    /** Moves towards something, like someone who looks at the TV, and presses it. */
    fun choose(what: BySelector, now: BySelector = By.focused(true)) {
        phone.wait(Until.hasObject(what), 10_000)
        fun where() = runCatching { phone.findObject(now)?.let { "${it.resourceName} ${it.visibleBounds}" to it.visibleBounds } }.getOrNull()
        var before: String? = null
        var isAcross = false
        repeat(50) {
            if (isChosen(what)) return press(KeyEvent.KEYCODE_DPAD_CENTER)
            val goal = runCatching { phone.findObject(what)?.visibleBounds }.getOrNull()
            val chosen = where()
            // There is nothing in that direction, so the other one comes first.
            if (chosen != null && chosen.first == before) isAcross = !isAcross
            before = chosen?.first
            press(if (goal == null || chosen == null) DOWN else way(chosen.second, goal, isAcross))
            // People also look where they are before they press again.
            val end = SystemClock.uptimeMillis() + 1_500
            while (SystemClock.uptimeMillis() < end && where()?.first == before) SystemClock.sleep(100)
        }
        throw AssertionError("The remote can't get to $what, and is at $before")
    }

    private fun way(from: Rect, to: Rect, isAcross: Boolean): Int {
        val (right, down) = to.centerX() - from.centerX() to to.centerY() - from.centerY()
        val across = if (abs(right) * 4 < from.width() + to.width()) null else if (right > 0) RIGHT else LEFT
        val along = if (abs(down) * 4 < from.height() + to.height()) null else if (down > 0) DOWN else UP
        return (if (isAcross) across ?: along else along ?: across) ?: if (abs(down) > abs(right)) (if (down > 0) DOWN else UP) else if (right > 0) RIGHT else LEFT
    }

    private fun isChosen(what: BySelector) = runCatching {
        phone.findObject(what)?.let { it.isFocused || it.hasObject(By.focused(true)) || it.parent?.isFocused == true } == true
    }.getOrDefault(false)
}
