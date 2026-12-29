# Phone app

Milestones 1 (`protocol` and `state`) and 2 (scan and status screens) are done.
Registration is not: a scanned code is read and shown but not saved, and the
app still broadcasts a fixed test ID.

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
| Nearby devices (`BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT`), Android 12+ | When you tap Start | Broadcast the ID and receive a status |
| `WAKE_LOCK` | At install | Keep retry and timeout timers running while starting or retrying. Approved by the project owner. |
| Notifications, Android 13+ | When you tap Start | Show that it is broadcasting. Optional. |

The camera is asked for on the scan screen, to read the QR code. The app never
scans for Bluetooth devices and asks for no location permission. Boot restart and
the battery exemption prompt belong to later milestones and are not declared.

The results above are from version 0.0.1-m0 (commit `3adc04c`). A second run of
it (run A2) logged all four statuses, including `conflict`, with `locked=true`.

On version 0.0.3-m0 (commit `310d630`), a 1-minute run on the S24 (run A3):
longest gap 7.9 s, and four status writes were logged, all with the screen on.
A 3-hour run of this version was stopped after about 8.5 minutes, when the
advertising code changed, so it shows nothing about a long run.

On version 0.0.4-m0 (commit `4673674`, run A4), all four statuses were written
and logged with the phone locked. The owner has since shortened the long run to
1 hour; its result is not yet recorded here, and spec section 11 still says 3
hours. A run without failures does not exercise the wake lock or the retry code.

## What has been checked without hardware

On 2026-12-29 and 30, on an Android 17 emulator with a virtual BLE central (Bumble):
the advertisement carried only flags and the test vector UUID, and was
connectable; status writes and rejections matched section 4.5, including with a
PIN lock; broadcasting resumed after disconnects, after Bluetooth off and on,
and after the process was killed; Stop ended it. An emulator has no radio and no
Samsung power management, so none of this counts towards milestone 0.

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

## Milestone 0 hardware test (Galaxy S24)

### Prepare the phone

1. Enable Developer options and USB debugging, connect it to the Mac, then:

   ```sh
   cd mobile
   adb install -r app/build/outputs/apk/debug/app-debug.apk
   ```

2. Set the battery options by hand (the app does not ask yet). Menu names vary a
   little between One UI versions.
   - Settings > Apps > Beacon > Battery > **Unrestricted**
   - Settings > Battery > Background usage limits > **Never sleeping apps**, add
     Beacon. If it is not offered there, check that it is Unrestricted and carry
     on. To confirm, `adb shell dumpsys deviceidle whitelist` should list
     `dev.proximity.phone`.
3. Open Beacon, tap **Start** and allow both prompts.

   Expected: "Waiting for confirmation" and "Broadcasting is on", and a
   notification.

### Run it

Follow "Milestone 0 hardware test" in `desktop/README.md` (run A, then run B)
with the desktop scanner.

| Spec check | Expected |
|---|---|
| Locked for 3 hours, within range | Run B: `gaps of 60 s or more: 0` |
| Status written while locked | `written and acknowledged`, and a `status write ... locked=true` line on the phone |
| Advertised UUID | `e707f56e-117f-3c9a-524b-1ea1b2c3d400`. The scanner prints device `7f3c9a524b1e`, instance `a1b2c3d4`; a tool such as nRF Connect shows the whole UUID. |
| Broadcasting after a connection ends | The scanner reports a first sighting after each status write |

After a `replaced` write the phone shows "No longer registered" and keeps
broadcasting. That is correct.

### Send back

- `run-a.log` and `run-b.log` from the Mac
- The phone's log:

  ```sh
  adb exec-out run-as dev.proximity.phone cat no_backup/events.log > phone-events.log
  ```

- The One UI and Android versions, and anything you touched during run B

Uninstall the test build when milestone 0 is finished. It stores the test device
ID as if it had been registered.

## Testing without the desktop app

Use nRF Connect on a second device (not this phone):

1. Scan and look for the service UUID above.
2. Connect, open service `bd849a75-c99f-4a29-93ce-c2c4a7da3490`, and write (with
   response) to `08c26f35-1c06-446c-b461-0c3fe8ad2e3c`: `0101` active, `0102`
   conflict, `0103` replaced.
3. Disconnect promptly. Android phones usually stop advertising while connected.

This checks the UUID and status writes, but is a poor way to measure 3 hours of
gaps.

## Renaming the app

Edit `app/src/main/res/values/branding.xml` and rebuild. A unit test fails if
either name appears anywhere else in code or build files. Documentation,
including this README, still has to be edited by hand.

## Notes and decisions

- `service/FeasibilityIdentity.kt` supplies the first test vector. It goes away
  when registration exists. `state.json` still gets its own random instance ID.
- Advertising uses `startAdvertisingSet` in legacy mode, approved by the project
  owner, so that the app is told if Android turns it off. Section 8's table
  names the older call's constants; the equivalents are a 250 ms interval for
  balanced mode, medium TX power, connectable and scannable, no time limit.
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
- A QR code's `v` must be written `1`; `1.0` is rejected.
- Retry delays start again from 5 s only once advertising has stayed on for 60 s.
- After 10 minutes of continuous failures the app stops keeping the processor
  awake, so later retries can be slower than the spec's delays.
- While a device stays connected to the phone, it may not be advertising.
  Nothing disconnects it.
- The refused-restart notification and a failed state save have not been
  triggered on any device.
- Restart after a reboot or app update is milestone 4 and is not built. After
  either, open the app and tap Start.
