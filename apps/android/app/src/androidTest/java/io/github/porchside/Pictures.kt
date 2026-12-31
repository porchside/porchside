package io.github.porchside

import android.content.pm.PackageManager
import android.os.SystemClock
import android.view.KeyEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.uiautomator.By
import androidx.test.uiautomator.BySelector
import java.io.File
import kotlin.concurrent.thread
import org.junit.Before
import org.junit.FixMethodOrder
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.MethodSorters

/** Takes the pictures for the README, with the made-up devices from e2e/demo-server.sh. They run in this order. */
@RunWith(AndroidJUnit4::class)
@FixMethodOrder(MethodSorters.NAME_ASCENDING)
class Pictures : AppTests() {
    private val context = InstrumentationRegistry.getInstrumentation().targetContext
    private val isTv = context.packageManager.hasSystemFeature(PackageManager.FEATURE_LEANBACK)
    private val server = tag("device Attic server")

    private fun shell(command: String) = phone.executeShellCommand(command)

    /** Every phone in a picture has a full battery. */
    @Before
    fun tidy() {
        shell("settings put global sysui_demo_allowed 1")
        for (one in listOf("enter", "clock -e hhmm 0941", "battery -e level 100 -e plugged false", "network -e wifi show -e level 4 -e fully true", "notifications -e visible false")) {
            shell("am broadcast -a com.android.systemui.demo -e command $one")
        }
        if (!isTv) phone.setOrientationNatural()
    }

    private fun openHome() = openHome("Maya", "Attic server")

    private fun open(what: BySelector) = if (isTv) choose(what, RIGHT, DOWN, LEFT, UP) else tap(what)

    private fun openMovies() {
        if (isTv) choose(tag("room Movies"), LEFT, DOWN, UP) else tap(tag("room Movies"))
        see(tag("film Sintel"))
    }

    private fun still(name: String, after: Long = 3_000) {
        // Posters and photos are still on their way.
        SystemClock.sleep(after)
        picture(name)
    }

    @Test
    fun test1Devices() {
        if (isTv) {
            ask("login", mapOf("name" to "Maya", "password" to password))
            openApp()
            choose(By.text("Find it"), DOWN, UP)
            val code = see(tag("code")).text
            see(tag("squares"))
            still("code")
            ask("pair/code/$code", mapOf("allow" to true))
        } else {
            openLink("Maya")
        }
        see(server, 40)
        still("devices")
    }

    @Test
    fun test2Films() {
        openHome()
        openMovies()
        if (isTv) press(RIGHT)
        still("movies")
        if (!isTv) phone.setOrientationLeft()
        open(tag("film Sintel"))
        see(By.textStartsWith("Subtitles come from"), 60)
        still("player", 2_000)
    }

    @Test
    fun test3Files() {
        openHome()
        open(server)
        see(tag("use Files"))
        still("device", 1_000)
        for (name in listOf("use Files", "file Photos", "file Summer")) open(tag(name))
        see(tag("file IMG_2041.jpg"))
        still("files", 5_000)
    }

    @Test
    fun test4Terminal() {
        if (isTv) return
        openHome()
        open(server)
        open(tag("use Terminal"))
        until("there is a prompt") { "maya" in phone.findObject(tag("terminal")).text }
        for (line in listOf("ls", "du -sh Photos Movies", "df -h /")) keys(line + "\n")
        still("terminal")
    }

    @Test
    fun test5Screen() {
        openHome()
        open(server)
        open(tag("use Screen"))
        if (isTv) {
            choose(tag("screen password"), DOWN, UP)
            keys(screenPassword)
        } else {
            phone.setOrientationLeft()
            type(screenPassword, "screen password")
        }
        done()
        until("the screen is open", 60) { !phone.hasObject(tag("screen password")) && phone.hasObject(tag("screen")) }
        still("screen", 6_000)
    }

    /** What the video in the README shows. */
    @Test
    fun test6Tour() {
        if (!isTv) return
        val slowly = { key: Int, times: Int ->
            repeat(times) {
                phone.pressKeyCode(key)
                SystemClock.sleep(650)
            }
        }
        for (speed in listOf("window_animation_scale", "transition_animation_scale", "animator_duration_scale")) shell("settings put global $speed 1")
        openHome()
        // Its posters are there from now on.
        openMovies()
        SystemClock.sleep(3_000)
        choose(tag("room Devices"), LEFT, UP)
        slowly(RIGHT, 1)
        val film = File(pictures, "tour.mp4")
        val recording = thread { shell("screenrecord --size 1280x720 --bit-rate 12000000 --time-limit 90 ${film.path}") }
        SystemClock.sleep(2_000)
        slowly(RIGHT, 2)
        slowly(DOWN, 1)
        slowly(LEFT, 3)
        choose(tag("room Movies"), DOWN)
        SystemClock.sleep(1_000)
        slowly(RIGHT, 3)
        slowly(LEFT, 2)
        press(KeyEvent.KEYCODE_DPAD_CENTER)
        see(By.textStartsWith("Subtitles come from"), 60)
        SystemClock.sleep(8_000)
        shell("pkill -INT screenrecord")
        recording.join(10_000)
        SystemClock.sleep(2_000)
    }
}
