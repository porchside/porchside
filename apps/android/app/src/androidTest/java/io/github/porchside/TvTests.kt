package io.github.porchside

import android.view.KeyEvent
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.By
import org.junit.FixMethodOrder
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.MethodSorters

/** Uses the app on a TV with only the remote. They run in this order. */
@RunWith(AndroidJUnit4::class)
@FixMethodOrder(MethodSorters.NAME_ASCENDING)
class TvTests : AppTests() {
    @Test
    fun test1SigningIn() {
        openApp()
        see(tag("address"))
        picture("welcome")
        choose(By.text("Find it"))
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
        choose(tag("room Movies"))
        see(tag("film Paper Lanterns"))
        picture("movies")
        for (title in listOf("Paper Lanterns", "Night Garden", "Old Reel")) {
            choose(tag("film $title"))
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
        choose(tag("device Attic"))
        see(tag("use Files"))
        picture("device")
        choose(tag("use Files"))
        choose(tag("file Notes"))
        choose(tag("file garden.txt"))
        see(By.textContains("Water the tomatoes"))
        picture("text")
        press(BACK, 3)
        choose(tag("use Terminal"))
        val shown = { phone.findObject(tag("terminal"))?.text ?: "" }
        until("there is a prompt") { "$" in shown() }
        choose(tag("command"))
        keys("echo sum-\$((40 + 2))")
        done()
        until("the sum is there") { "sum-42" in shown() }
        picture("terminal")
    }

    @Test
    fun test4Screen() {
        openHome()
        choose(tag("device Attic"))
        choose(tag("use Screen"))
        choose(tag("screen password"))
        keys(screenPassword)
        done()
        until("the screen is open", 60) { !phone.hasObject(tag("screen password")) && phone.hasObject(tag("screen")) }
        Thread.sleep(4_000)
        press(RIGHT, 4)
        press(KeyEvent.KEYCODE_DPAD_CENTER)
        picture("screen")
        press(BACK)
        see(By.text("Back to the screen"))
        picture("screen, tools")
        choose(tag("Type something"))
        keys("touch /tmp/typed-by-an-android-tv")
        done()
        choose(By.text("Enter"))
        choose(By.text("Close the screen"))
        see(tag("use Screen"))
    }

    @Test
    fun test5Settings() {
        openHome()
        choose(tag("room Settings"))
        see(tag("settings Phones and TVs"))
        picture("settings")
        choose(tag("settings People"))
        choose(By.text("Add someone"))
        see(tag("person name"))
        Thread.sleep(2_000)
        picture("add someone")
        // Once more if there is a keyboard to close first.
        until("the form is closed") {
            press(BACK)
            Thread.sleep(1_500)
            !phone.hasObject(tag("person name"))
        }
        see(By.text("Add someone"))
    }
}
