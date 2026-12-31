package io.github.porchside

import android.view.KeyEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.By
import org.junit.FixMethodOrder
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.MethodSorters

private const val UP = KeyEvent.KEYCODE_DPAD_UP
private const val DOWN = KeyEvent.KEYCODE_DPAD_DOWN
private const val LEFT = KeyEvent.KEYCODE_DPAD_LEFT
private const val RIGHT = KeyEvent.KEYCODE_DPAD_RIGHT
private const val BACK = KeyEvent.KEYCODE_BACK

/** Uses the app on a TV with only the remote. They run in this order. */
@RunWith(AndroidJUnit4::class)
@FixMethodOrder(MethodSorters.NAME_ASCENDING)
class TvTests : AppTests() {
    private fun openHome() {
        openApp()
        see(tag("device Attic"), 60)
    }

    @Test
    fun test1SigningIn() {
        openApp()
        see(tag("address"))
        picture("welcome")
        choose(By.text("Find it"), DOWN, UP)
        val code = see(tag("code")).text
        see(tag("squares"))
        picture("code")
        // As if someone had said yes on their phone.
        ask("login", mapOf("name" to "Alex", "password" to password))
        ask("pair/code/$code", mapOf("allow" to true))
        see(tag("device Attic"), 40)
        picture("devices")
    }

    @Test
    fun test2Films() {
        openHome()
        choose(tag("room Movies"), LEFT, DOWN, UP)
        see(tag("film Paper Lanterns"))
        picture("movies")
        for (title in listOf("Paper Lanterns", "Night Garden", "Old Reel")) {
            choose(tag("film $title"), RIGHT, DOWN, LEFT, UP)
            watch(from = 3.0)
            picture("film $title")
            press(KeyEvent.KEYCODE_MEDIA_FAST_FORWARD)
            watch(from = 31.0)
            press(BACK)
            if (!phone.wait(androidx.test.uiautomator.Until.hasObject(tag("film $title")), 3_000)) press(BACK)
            see(tag("film $title"))
        }
    }

    @Test
    fun test3FilesAndTerminal() {
        openHome()
        choose(tag("device Attic"), RIGHT, DOWN, LEFT, UP)
        see(tag("use Files"))
        picture("device")
        choose(tag("use Files"), RIGHT, DOWN, LEFT, UP)
        choose(tag("file Notes"), RIGHT, DOWN, LEFT, UP)
        choose(tag("file garden.txt"), RIGHT, DOWN, LEFT, UP)
        see(By.textContains("Water the tomatoes"))
        picture("text")
        press(BACK, 3)
        choose(tag("use Terminal"), RIGHT, DOWN, LEFT, UP)
        val shown = { phone.findObject(tag("terminal"))?.text ?: "" }
        until("there is a prompt") { "$" in shown() }
        choose(tag("command"), DOWN, LEFT, UP)
        keys("echo sum-\$((40 + 2))\n")
        until("the sum is there") { "sum-42" in shown() }
        picture("terminal")
    }

    @Test
    fun test4Screen() {
        openHome()
        choose(tag("device Attic"), RIGHT, DOWN, LEFT, UP)
        choose(tag("use Screen"), RIGHT, DOWN, LEFT, UP)
        choose(tag("screen password"), DOWN, UP)
        keys(screenPassword + "\n")
        until("the screen is open", 60) { !phone.hasObject(tag("screen password")) && phone.hasObject(tag("screen")) }
        Thread.sleep(4_000)
        press(RIGHT, 4)
        press(KeyEvent.KEYCODE_DPAD_CENTER)
        picture("screen")
        press(BACK)
        see(By.text("Back to the screen"))
        picture("screen, tools")
        choose(By.text("Close the screen"), DOWN, UP)
        see(tag("use Screen"))
    }

    @Test
    fun test5Settings() {
        openHome()
        choose(tag("room Settings"), LEFT, DOWN, UP)
        see(tag("settings Phones and TVs"))
        picture("settings")
    }
}
