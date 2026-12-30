# Phone app

Milestones 1 to 5 are done: protocol and state, the two screens, registration,
restart after a reboot, update or Bluetooth toggle, and permissions and battery
optimisation. Milestone 6, the end-to-end test, has been run in part.

**Milestone 0 status: not passed.** On 2026-12-30 the project owner dropped the
long locked-phone test and moved on. Only short runs have been made on a Galaxy
S24, so it is **not known whether broadcasting survives long idle periods**.
Spec section 11 still describes the 3-hour test.

This is a prototype with no authentication. It is not a secure system and is not
proof of attendance.

## Setup

- JDK 17 or newer (built with 21).
- Android SDK with platform 37.2. On a Mac:

  ```sh
  brew install --cask android-commandlinetools
  sdkmanager --licenses
  sdkmanager "platform-tools" "platforms;android-37.2"
  ```

- Point the build at the SDK:

  ```sh
  export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
  ```

## Building

```sh
cd mobile
./gradlew testDebugUnitTest   # unit tests
./gradlew assembleDebug       # app/build/outputs/apk/debug/app-debug.apk
```

The first build needs the internet. The app itself never does, and has no
internet permission. The barcode library (ML Kit) asks for network access and
includes Google's usage reporting; the manifest removes both, and the unit test
task fails if either comes back.

The APK is signed with this computer's debug key (`~/.android/debug.keystore`).
A build from another computer will not install over it.

After changing a dependency, update the lock file:
`./gradlew dependencies app:dependencies --write-locks`.

## Permissions

| Permission | Asked | Why |
|---|---|---|
| Nearby devices (`BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT`), Android 12+ | After scanning | Broadcast the ID and receive a status |
| `WAKE_LOCK` | At install | Keep retry and timeout timers running while starting or retrying. Approved by the project owner. |
| Notifications, Android 13+ | After scanning | Show that it is broadcasting. Optional. |

The camera is asked for on the scan screen, to read the QR code. The app never
scans for Bluetooth devices and asks for no location permission.
`RECEIVE_BOOT_COMPLETED` is granted at install, to restart after a reboot.

After registration the app asks to be exempted from battery optimisation
(`REQUEST_IGNORE_BATTERY_OPTIMIZATIONS`). On Samsung phones it also offers a
button to the "Never sleeping apps" list, until the battery exemption is given.
Each warning on the status screen has
a button that goes to where it can be put right. Google Play restricts which
apps may ask for the exemption this way, which matters only if this app is ever
published there.

## What has been checked without hardware

On 2026-12-29 and 30, on an Android 17 emulator with a virtual BLE central (Bumble):
the advertisement carried only flags and the test vector UUID, and was
connectable; status writes and rejections matched section 4.5, including with a
PIN lock; broadcasting resumed after disconnects, after Bluetooth off and on,
and after the process was killed; Stop ended it. An emulator has no radio and no
Samsung power management, so none of this counts towards milestone 0.

For milestone 4, the emulator kept broadcasting, or resumed it, after being
swiped from recents, an app update, Bluetooth off and on, and a reboot (after
unlock). After Stop, neither a reboot nor an update started it. None of this has
been tried on the S24.

## Still to check on a real phone

Confirmed on the S24: broadcasting restarted by itself after an app update with
the screen off (0.0.11-m5), stayed stopped after an update when Stop had been
pressed (0.0.10-m4), and came back after Bluetooth was turned off and on
without a tap on Start (0.0.11-m5).

Not yet confirmed (spec section 12): a swipe from recents, a reboot, a locked status write showing in
the notification, reinstalling, and renaming the app. The Samsung "Never
sleeping apps" button has not been tapped on the phone.

Postponed by the project owner on 2026-12-30: every check listed above, the
two-phone test and the duplicate ID checks (item 11).

Also postponed, on compatibility. The app has run only on the S24 and an
Android 17 emulator:

- Android 8 to 16, starting with 8 and 11 on the emulator (screens, permissions,
  restart).
- A phone from another maker, left locked for an hour, checking the desktop
  history for false departures. Some makers are reported to stop background apps
  aggressively.

## First test with the real desktop app

2026-12-30, Galaxy S24, version 0.0.10-m4, from the phone's log and the
desktop's database:

- A scanned code registered the phone, which showed "Registered".
- The desktop recorded an arrival, a departure and a second arrival.
- "Block now" reached the phone as "No longer registered".
- The desktop stopped and restarted scanning, as for its Bluetooth being
  switched off and on.
- The phone was unlocked and its screen on for both status writes.
- Not tried: a conflict between two phones, and reinstalling the app.

## Results so far on a Galaxy S24

Run A, 2026-12-29, Android 17, One UI 9.0, 5.7 minutes, from the phone and
scanner logs:

- The scanner heard the phone 247 times; longest gap 12.3 s.
- Median signal: -69 dBm at 1 m, -87 dBm in the next room.
- `active`, `replaced`, `active` were written and logged by both sides, and the
  phone was heard again 0.6 to 3.4 s after each.
- The screen stayed on, so no write was tested with the phone locked.
- A `conflict` write sent right after another failed on the Mac with
  `Device not found` and never reached the phone's log.
- The `room` distance was not marked.

### Later runs

Run A above was made with version 0.0.1-m0 (commit `3adc04c`). A second run of
it (run A2) logged all four statuses, including `conflict`, with `locked=true`.

On version 0.0.3-m0 (commit `310d630`), a 1-minute run on the S24 (run A3):
longest gap 7.9 s, and four status writes were logged, all with the screen on.
A 3-hour run of this version was stopped after about 8.5 minutes, when the
advertising code changed, so it shows nothing about a long run.

On version 0.0.4-m0 (commit `4673674`, run A4), all four statuses were written
and logged with the phone locked. The owner has since shortened the long run to
1 hour; its result is not yet recorded here, and spec section 11 still says 3
hours. A run without failures does not exercise the wake lock or the retry code.

## Protocol version 2

The app speaks version 2 only (milestones 1 to 4 of the version 2 work), so it
needs a desktop that does too. A version 1 registration becomes "No longer
registered" on upgrade and needs a new code.

**Cancel** appears while a registration is waiting, and warns first once a check
number has been shown. The number is kept in memory only, so if Android closes the
app while it waits, the screen says so and what to do.

Details of the stored state that the spec leaves open:

- `waiting` is worked out, not stored, so that the current ID keeps its status.
- There are three sets of Keystore keys, so that a new exchange never writes over
  a set in use. `keys` in `state.json`, on the ID and on `pending`, names each.
- A status is checked against every ID held, whichever one is being broadcast.
- A status for an ID of ours whose key cannot be fetched or used is answered with
  an error, so that the desktop sends it again.
- A wrong tag on the pairing characteristic makes new keys for every connection,
  including one that had only read `C`. Once a write is accepted, no other
  connection can change or restart anything.
- The code changes on an exact alarm that is allowed while idle. That needs no
  permission while the app is exempt from battery optimisation; without the
  exemption Android may deliver it late.
- With an ID but no keys for it, nothing is broadcast and the app says so.

Checked on an Android 17 emulator with a virtual central, on 2026-12-30: the
upgrade from a version 1 file, a registration with long writes and reads, one
dropped link, the signed `active` and `replaced`, and a code change on time with
the screen off and the phone forced into deep idle. None of this has been tried
on Android 8. The next section says what has been seen on a real phone.

### Version 2 on a Galaxy S24, with the desktop app

2026-12-30, with the desktop on an M2 Mac. Each line was seen in the phone's log
or the desktop's database; times are UTC.

- The upgrade from a version 1 registration: the phone stopped broadcasting it.
- Registration, twice, each `active` acknowledged (07:02, 07:04). The desktop
  showed the phone present 5 to 10 s after **Matches**.
- A second code scanned at 07:02:41 and not confirmed: the old registration
  carried on.
- **Block now** at 07:03: `replaced` accepted with the phone locked.
- Code changes at 07:15 and 07:30 with the screen off: the desktop accepted both,
  with no break in the visit from 07:04 to 07:32.
- Walking away and back: the desktop recorded a departure at 07:32:50 and a new
  arrival at 07:36:39. It was set to arrive at -70 dBm, leave at -80 dBm, with a
  60 s leave time, not the spec's 180 s. The phone was still heard faintly while
  away, so this shows leaving on a weak signal, not on silence.

The owner reports, with no log of it, that the check numbers matched and that the
screen texts, **Does not match** and **Cancel** behaved.

Not tested:

- A code change in deep sleep (the log shows no `doze=true` in that session), or
  a long or overnight lock.
- A dropped link during the key exchange, two phones scanning one code, and
  `active` arriving after 3 minutes.
- Reboot, app update and Bluetooth off and on while registered with version 2.
- Reinstall, Android 8, and more than one phone.

Not known, because the project owner dropped both tests for lack of devices:
whether one desktop hears 1000 phones in a room, and whether the code keeps
changing through a long lock. If it stops changing, the desktop will show the
phone as away.

## Wording

On 2026-12-30 the project owner asked for messages written for the person being
registered, who does not run the desktop app. The screens speak of "your
administrator" and of the phone's "signal", and do not name the desktop app. This
departs from the words in spec sections 7 and 10.

## Info view

**Info** on the status screen shows the IDs, the details the app can read about
the phone, and the event log as it is written.

## Registering

There is no Start or Stop button: a phone with an ID broadcasts whenever Bluetooth
is on and the permission is given. The older results below that mention Stop are
from before that change.

The app opens on the scanner until it has an ID. Scan the code the desktop shows:

```json
{"v":2,"id":"7f3c9a524b1e","s":"000102030405060708090a0b0c0d0e0f"}
```

The phone broadcasts the pairing frame, exchanges keys with the desktop and shows
a 6-digit check number to compare with the laptop. **Scan new code** replaces the
ID after asking.

To install and to read the phone's log:

```sh
adb install -r app/build/outputs/apk/debug/app-debug.apk
adb exec-out run-as dev.proximity.phone cat no_backup/events.log > phone-events.log
```

For reliable broadcasting on Samsung phones, set Settings > Apps > Beacon >
Battery > **Unrestricted**, which is what the exemption prompt does.

## Testing without the desktop app

A generic tool such as nRF Connect can see the advertisement and its service UUID
(`e707f56e-22` while registering, `e707f56e-21` afterwards, then the device ID and
a code). It cannot complete a registration or sign a status; that needs the
desktop or a script that does the key exchange of section 4.5.

## Renaming the app

Edit `app/src/main/res/values/branding.xml` and rebuild. A unit test fails if
either name appears anywhere else in code or build files. Documentation,
including this README, still has to be edited by hand.

## Notes and decisions

- A force stop blocks the app until it is opened again. Opening it then resumes
  broadcasting. Android 15 and later do this by
  sending the boot broadcast.
- After a reboot, broadcasting starts again only once the phone has been
  unlocked. Before that Android keeps the saved state unreadable.
- The GATT server stays open when the ID changes, as an exchange may be using it.
- If a required permission is refused after scanning, the new ID stays saved and
  the warning on the status screen asks again.
- Advertising uses `startAdvertisingSet` in legacy mode, approved by the project
  owner, so that the app is told if Android turns it off. Section 8's table
  sets a 1 second interval, medium TX power, connectable and scannable, no time
  limit. A new code replaces the data of the running advertisement.
- "Restart advertising if needed" after a disconnect: Android cannot say whether
  an advertisement is still running, so a replacement is always started, and the
  old one stopped once it is on air. This includes disconnects of other BLE
  devices, such as a watch. A start with no answer in 5 seconds counts as failed.
- If Android refuses to let the service run, a notification says broadcasting
  has stopped, if notifications are allowed.
- A GATT server that does not report its service within 5 seconds is reopened,
  on the same retry schedule as advertising.
- The event log is `events.log`, capped at about 1 MB plus one older file. It
  records no device addresses or names.

## Known problems and limits

- Real-radio testing so far is short runs only.
- Android 8 to 16 have not been run at all.
- A QR code's `v` must be written `2`; `2.0` is rejected.
- Retry delays start again from 5 s only once advertising has stayed on for 60 s.
- After 10 minutes of continuous failures the app stops keeping the processor
  awake, so later retries can be slower than the spec's delays.
- While a device stays connected to the phone, it may not be advertising.
  Nothing disconnects it.
- The refused-restart notification and a failed state save have not been
  triggered on any device.
