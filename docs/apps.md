# The apps

There is one app for Apple's devices (iPhone, iPad and Apple TV) and one for
Android's (phones, tablets and TVs). Both are native, and work with any
Porchside: they ask for its address when they start.

They aren't in the app stores yet. Until then, you can build them yourself.

## Sign in

- **On a phone or tablet:** in the browser, open Settings, then Phones and TVs,
  and choose **Add a phone**. Read the picture with the phone's camera. Or type
  the address, your name and your password.
- **On a TV:** the TV shows a code. On your phone or in the browser, open
  Settings, then Phones and TVs, choose **Add a TV** and type the code. Nothing
  has to be typed with the remote except the address.

Under Phones and TVs you also see what is signed in, and can sign it out.

## What works where

All of them do the same things. Only how they are used is different:

| | Phones and tablets | TVs |
| --- | --- | --- |
| Movies with subtitles | Upright or sideways | With the remote's play and skip buttons |
| Files | Look at them, move and rename them, send them to a device, or from and to the phone | The same, but only between devices |
| Terminal | With extra keys, such as Ctrl, Esc and arrows | With a line to type commands into, or a real keyboard |
| Screens | A tap clicks, one finger scrolls and two zoom. Or use it like a touchpad | The remote moves the pointer. Keyboards work too, and on Android TV also a mouse |
| Devices, people and settings | Everything | Everything |

## Build them

Everything that isn't about how things look is in `apps/core`, which is written
in Rust and used by both apps. You need [Rust](https://rustup.rs) for it.

**Apple**, with Xcode 26 or newer:

```sh
apps/apple/build-core.sh
open apps/apple/Porchside.xcodeproj
```

Choose your team under Signing & Capabilities to put it on your own device.

**Android**, with Android Studio, its NDK and `cargo install cargo-ndk`:

```sh
apps/android/build-core.sh
```

Then open `apps/android` in Android Studio, or run `./gradlew assembleDebug` in it.

Run `build-core.sh` again after changing something in `apps/core`.

## How they are tested

`apple.yml` and `android.yml` in `.github/workflows` build them, and use them
like a person does: on a simulated iPhone, Apple TV, Android phone and Android
TV, with a real server and real computers. The Android phone also turns into a
tablet for a while, and the small app that people would get is started as well.
Pictures of what was shown are kept for a week.
