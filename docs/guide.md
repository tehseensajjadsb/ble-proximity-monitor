# Proximity logger

Guide to the phone and desktop apps, version 2. 30 December 2026.

A Bluetooth logger of who is nearby. Registered Android phones send a signal; a computer hears them and keeps the history.

![Figure](images/guide/01.png)

> A prototype. Not for access control, unlocking, or proof that someone attended. No internet connection, no analytics.

| If you are | Read |
| --- | --- |
| Being registered | Using the phone app |
| The administrator | Using the desktop app |
| Changing the code | How it works, and Developer notes |
| Deciding whether to rely on it | What has been tested |

## Using the phone app

### Set up, once

1. Install the app. If Android asks, allow installing from that source.
1. Ask your administrator for a code and **scan** it. Allow the camera.
1. Allow **Nearby devices**, notifications, and running in the background.
1. Show the **check number** to your administrator.

| ![Figure](images/guide/02.png) | ![Figure](images/guide/03.png) | ![Figure](images/guide/04.png) |
| :---: | :---: | :---: |
| Waiting: show the number | Done | Ended: ask for a new code |

### What the screen is telling you

| Top card | Meaning | What to do |
| --- | --- | --- |
| **Not registered** | No code scanned | Ask for a code |
| **Waiting for approval** | Code scanned | Stay close to the computer |
| **Registered** | All set | Keep Bluetooth on |
| **No longer registered** | Registration ended | Ask for a new code |

| Second card | Meaning |
| --- | --- |
| **Signal on** | The phone is sending. It cannot tell whether anyone hears it. |
| **Signal off** | It is not sending. The card says why. |

There is no on/off button: a registered phone sends whenever Bluetooth is on and **Nearby devices** is allowed. After restarting the phone, unlock it once.

### If something goes wrong

| Situation | Do this |
| --- | --- |
| Check numbers differ | Administrator chooses **Does not match**. Scan a new code. |
| Still waiting after 2 minutes | Stay close to the computer, or ask for a new code. |
| Waiting, but the number has gone | Administrator chooses **Does not match**. Scan a new code. |
| You want to stop waiting | **Cancel**. If already approved, you must register again. |
| A red warning triangle | Press the button under the message. |
| Samsung phone | Also add the app to **Never sleeping apps** if offered. |

### Permissions

| Permission | Why |
| --- | --- |
| Camera | Scan the code |
| Nearby devices | Send the signal, receive status |
| Notifications | Show that the signal is on |
| Run in the background | Keep sending while locked |

**Info** shows the phone's details and a live activity log, for support.

## Using the desktop app

The desktop app hears registered phones, decides who is near, and keeps the history.

### Register a phone

1. On **Users**, type a name and choose **Add and register**. A QR code appears for 2 minutes.
1. Scan it with the phone app.
1. Compare the 6-digit number with the one **on the phone itself**.
1. Same: **Matches**. Different: **Does not match**, then start again.

![Figure](images/guide/05.png)

Nothing is registered until you press Matches. Example data.

> Phone shows a number but the desktop does not? Scan the same code again.

### Who is here: Live

![Figure](images/guide/06.png)

Example data.

| State | Meaning | What to do |
| --- | --- | --- |
| **Present** | Heard strongly enough | Nothing |
| **Away** | Not heard, or too weak | Nothing |
| **Phone clock is wrong** | Its codes are for another time | Correct the phone's clock |
| **No phone** | Nothing registered | Register one |

### When a visit starts and ends

![Figure](images/guide/07.png)

Signal is averaged over 30 s. "Left" is the last moment it was above the leave line.

The lines and times are on **Settings**. Signal strength is not distance. Sleep, quitting or Bluetooth off marks open visits **Interrupted**.

### Manage users

![Figure](images/guide/08.png)

Open a user with + to see their phones. Example data.

| To | Do this |
| --- | --- |
| Replace a phone | **Re-register**. The old one stops counting after you press Matches. |
| Stop a lost phone | **Block now**. Permanent: it needs a new code. |
| Look back | **History**: filter by user and date. |
| Check odd broadcasts | **Alerts**: invalid codes and blocked phones heard. |

## How it works

### Registering

![Figure](images/guide/09.png)

The secret travels only on screen, so a listener cannot take part. The number comparison catches a second phone that scanned the same code.

### Being heard

![Figure](images/guide/10.png)

The **code** is made with the phone's key and changes every 15 minutes, on an alarm, even while locked. The computer ignores a signal with a wrong code.

### The life of a phone's ID

![Figure](images/guide/11.png)

A phone keeps its old registration until the new one is approved. Status messages are signed and numbered, so they cannot be forged or replayed.

### What it does not stop

| Risk | What could happen |
| --- | --- |
| Replay | A copied signal works for up to 30 minutes (45 if the phone clock is ahead). |
| Relay | A live signal forwarded from elsewhere is not detected. |
| Lending | Someone else carries the phone. |
| Stolen database | Anyone who can read it has the keys. |
| Tracking | The device ID is sent openly. |
| Jamming | Radio noise can make phones seem away. |

Exact bytes, key derivation and test vectors are in [protocol.md](protocol.md).

## Developer notes

### Phone

Kotlin and Jetpack Compose, Android 8 or later, in `mobile/`.

![Figure](images/guide/12.png)

| Task | Command, in `mobile/` |
| --- | --- |
| Set the SDK (platform 37.2) | `export ANDROID_HOME=<sdk folder>` |
| Test | `./gradlew testDebugUnitTest lintDebug` |
| Build | `./gradlew assembleDebug` |
| Install | `adb install -r app/build/outputs/apk/debug/app-debug.apk` |
| Read the log | `adb exec-out run-as dev.proximity.phone cat no_backup/events.log` |
| Rename the apps | Edit `res/values/branding.xml` |

> The APK is a debug build signed with one computer's key. Anyone with USB debugging access to an unlocked phone can read the app's files.

### Desktop

Tauri 2: a Rust core in `desktop/src-tauri`, Svelte and TypeScript screens in `desktop/src`, SQLite.

![Figure](images/guide/13.png)

| Task | Command, in `desktop/` |
| --- | --- |
| Run with real Bluetooth | `npm run tauri dev` |
| Run with simulated phones | `npm run sim` (separate data) |
| Test | `(cd src-tauri && cargo test)` and `npm run check && npm test` |
| Build the Mac installer | `scripts/build-release.sh` |

| On a Mac, in the app data folder | Holds |
| --- | --- |
| `master.db` | Users, phones, history, keys |
| `master.v1-backup-<time>.db` | Backup copy made when the app upgrades its database |
| `logs/app.log` | Connections and errors, in UTC |

> The database holds each phone's keys and is not encrypted. Protect the computer and its copies.

## What has been tested

### Phone

Phone app 0.2.1. Real-phone tests used a Galaxy S24, on a version that differs only in wording.

| Phone behaviour | Status |
| --- | --- |
| Registration and approval | **Confirmed** |
| Registration ended while the phone was locked | **Confirmed** |
| An unfinished second scan leaves the first registration | **Confirmed** |
| Code changes with the screen off | **Confirmed** |
| Check numbers match; Does not match; Cancel | **Seen, not logged** |
| Dropped link during registration | **Emulator only** |
| Code change in deep sleep | **Emulator only** |
| Long or overnight lock | **Not tested** |
| Reboot, app update, Bluetooth off and on | **Not tested** |
| Reinstall; Android 8; other phone makers | **Not tested** |

### Desktop

Real hardware means an M2 Mac and a Galaxy S24, on 30 December 2026.

| Desktop behaviour | Status |
| --- | --- |
| Register with the number check | **Confirmed** |
| Phone told it is registered, or blocked | **Confirmed** |
| Block now and register again | **Confirmed** |
| One walk out of range and back (leave time set to 60 s) | **Confirmed** |
| New codes accepted with the phone screen off | **Confirmed** |
| Clock warning, invalid and copied broadcasts | **Simulator only** |
| 1000 registered phones (engine only) | **Simulator only** |
| Default 180 s leave time on a walk | **Not tested** |
| Phone reboot, Bluetooth off and on, overnight lock | **Not tested** |
| More than one real phone, or 1000 in a room | **Not tested** |
| Mac sleep | **Not tested** |
| Windows (never built), Linux | **Not tested** |

> A prototype: not for access control, and not proof that a person attended.
