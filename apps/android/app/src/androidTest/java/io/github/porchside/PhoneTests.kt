package io.github.porchside

import android.os.SystemClock
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.uiautomator.By
import androidx.test.uiautomator.Direction
import java.util.regex.Pattern
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.FixMethodOrder
import org.junit.Test
import org.junit.runner.RunWith
import org.junit.runners.MethodSorters

/** Uses the app on a phone or tablet. They run in this order. */
@RunWith(AndroidJUnit4::class)
@FixMethodOrder(MethodSorters.NAME_ASCENDING)
class PhoneTests : AppTests() {
    private fun back() {
        phone.pressBack()
        SystemClock.sleep(500)
    }

    @Test
    fun test1SigningIn() {
        openApp("")
        type(address, "address")
        picture("welcome")
        done()
        type("Alex", "name")
        done()
        see(tag("password")).text = "wrong password"
        done()
        see(tag("problem"))
        type(password, "password")
        phone.pressEnter()
        see(tag("device Attic"), 40)
        see(tag("device Garden shed"))
        picture("devices")
    }

    @Test
    fun test2Files() {
        openHome()
        tap(tag("device Attic"))
        see(tag("use Files"))
        picture("device")
        tap(tag("use Files"))
        see(tag("file Notes"))
        picture("files")

        tap(By.desc("Add"))
        tap(By.text("New folder"))
        type("Seeds", "file name")
        tap(By.text("Create folder"))
        hold(tag("file Seeds"))
        tap(By.text("Rename"))
        type("Seeds 2027", "file name")
        tap(By.text("Rename"))
        hold(tag("file Seeds 2027"))
        tap(By.text("Delete"))
        see(By.text(Pattern.compile("Delete Seeds.*")))
        tap(By.text("Delete"))
        gone(tag("file Seeds 2027"))

        tap(tag("file Notes"))
        hold(tag("file garden.txt"))
        tap(By.text("Send to a device"))
        tap(tag("to Kitchen"))
        tap(tag("folder Pictures"))
        tap(By.text("To Pictures"))
        see(tag("note"))
        tap(tag("file garden.txt"))
        see(By.textContains("Water the tomatoes"))
        picture("text")
        back()

        hold(tag("file garden.txt"))
        tap(By.text("Download"))
        see(By.text("garden.txt is in your downloads"))
        back()
        tap(tag("file Pictures"))
        see(tag("file garden.txt"))
    }

    @Test
    fun test3Films() {
        openHome()
        tap(By.text("Movies"))
        see(tag("film Paper Lanterns"))
        see(tag("show The Long Porch"))
        picture("movies")
        // One that it plays by itself, one with a sound that it may not know,
        // and one that has to be converted.
        for (title in listOf("Paper Lanterns", "Night Garden", "Old Reel")) {
            tap(tag("film $title"))
            watch(from = 3.0)
            picture("film $title")
            if (!phone.hasObject(By.desc("Forward 30 seconds"))) phone.click(phone.displayWidth / 2, phone.displayHeight / 4)
            tap(By.desc("Forward 30 seconds"))
            watch(from = 31.0)
            back()
            see(tag("film $title"))
        }
        // It remembers where someone was.
        see(By.text("Carry on watching"))
        see(tag("page")).scroll(Direction.DOWN, 1f)
        tap(tag("show The Long Porch"))
        see(tag("film Episode 1"))
        picture("show")
    }

    @Test
    fun test4Terminal() {
        openHome()
        tap(tag("device Attic"))
        tap(tag("use Terminal"))
        val shown = { phone.findObject(tag("terminal"))?.text ?: "" }
        until("there is a prompt") { "$" in shown() }
        keys("echo sum-\$((40 + 2))\n")
        until("the sum is there") { "sum-42" in shown() }
        tap(By.text("Ctrl"))
        keys("l")
        until("the terminal is empty") { "sum-42" !in shown() }
        keys("ls\n")
        until("the folders are there") { "Notes" in shown() }
        picture("terminal")
        tap(By.desc("Close"))
        see(tag("use Terminal"))
    }

    @Test
    fun test5Screen() {
        openHome()
        tap(tag("device Attic"))
        tap(tag("use Screen"))
        see(tag("screen password"))
        picture("screen, sign in")
        type(screenPassword, "screen password")
        phone.pressEnter()
        see(By.desc("Keyboard"), 60)
        SystemClock.sleep(3_000)
        see(tag("screen")).click()
        keys("touch /tmp/typed-by-an-android-phone\n")
        SystemClock.sleep(2_000)
        picture("screen")
        tap(By.desc("Close"))
        see(tag("use Screen"))
    }

    @Test
    fun test6Settings() {
        openHome()
        tap(By.text("Settings"))
        see(tag("settings You"))
        picture("settings")
        tap(tag("licences"))
        see(By.textContains("async-trait"))
        back()
        tap(tag("settings People"))
        tap(By.text("Add someone"))
        type("Sam", "person name")
        type("a long enough password", "first password")
        tap(By.text("Add"))
        gone(tag("first password"))
        see(By.text("Sam"))
        picture("people")
        back()

        tap(tag("settings Phones and TVs"))
        tap(By.text("Add a phone"))
        see(tag("squares"))
        picture("add a phone")
        tap(By.text("Done"))

        val tv = ask("pair", mapOf("name" to "Test TV"))
        tap(By.text("Add a TV"))
        type(tv.getString("code"), "tv code")
        tap(By.text("Next"))
        see(By.text("Yes, sign it in"))
        picture("add a tv")
        tap(By.text("Yes, sign it in"))
        see(tag("linked"))
        assertEquals("Alex", ask("pair/finish", mapOf("secret" to tv.getString("secret"))).getString("name"))
        tap(By.text("Done"))
        see(By.text("Test TV"))
        back()

        tap(tag("settings You"))
        see(By.text("Appearance"))
        picture("you")
        assertTrue(see(tag("page")).let { page ->
            generateSequence { page.scroll(Direction.DOWN, 1f) }.take(5).any { phone.hasObject(tag("sign out")) }
        })
        tap(tag("sign out"))
        see(tag("address"))
    }

    @Test
    fun test7OpeningALink() {
        openLink("Alex")
        see(tag("device Attic"), 40)
    }

    /** Tablets have more room, with the parts of the app at the side. */
    @Test
    fun test8Tablet() {
        phone.executeShellCommand("wm size 1600x2560")
        phone.executeShellCommand("wm density 320")
        try {
            openHome()
            picture("tablet")
            tap(tag("room Movies"))
            see(tag("film Old Reel"))
            picture("tablet, movies")
            tap(tag("room Settings"))
            see(tag("settings People"))
            tap(tag("room Devices"))
            tap(tag("device Attic"))
            tap(tag("use Files"))
            see(tag("file Notes"))
            picture("tablet, files")
        } finally {
            phone.executeShellCommand("wm size reset")
            phone.executeShellCommand("wm density reset")
        }
    }
}
