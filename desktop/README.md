# Desktop app

Milestones 1 to 5 are built: the engine in `src-tauri/`, a window with the five
screens in `src/`, the tray, handling of interruptions, and real Bluetooth
scanning, registration and status writes. `feasibility/` is the command-line
scanner from milestone 0.

On 2026-12-30 the owner ran the phone test below (M2 Mac, Galaxy S24). The app's
history shows the registration, two visits, the block, the blacklisted phone
heard afterwards, and scanning stopping and starting again. The owner confirmed
that the phone showed the right status both when registered and when no longer
registered.

## Protocol version 2

Approved by the project owner on 2026-12-30 (spec 2.0). All 4 milestones are
built and tested with the simulator. With a Galaxy S24 and an M2 Mac, the logs
of 2026-12-30 show registration, status writes and blocking working, and one
walk out of range and back, recorded as two visits. The settings in force,
read from the database during the test, were enter -70 dBm, leave -80 dBm and
leave time 60 s, so the walk does not show how the default 180 s behaves. The owner postponed the other hardware tests
(phone reboot, Bluetooth off and on, overnight lock, more than one phone), so
those are unproven. Windows has not been built or run.

**The first start of this version changes the real database** (`npm run tauri
dev`, or a new build): it blacklists every version 1 registration, so each phone
must be registered again, with the version 2 phone app. `npm run sim` keeps its
own data and is safe to try first.

- The upgrade first copies the database to `master.v1-backup-<time>.db` beside
  it. To go back, quit the app and put that copy in place of `master.db`
  (removing `master.db-wal` and `master.db-shm`).
- The command-line scanner in `feasibility/` still speaks version 1.
- With 1000 simulated phones, the slowest second of engine work took about
  0.13 s in a development build on an M2 Mac.

Not proven, because the owner dropped both tests for lack of devices: that one
desktop hears 1000 phones in a room, and that a phone's code keeps changing
through a long lock.

## Running

Needs Rust and Node 22.12 or later (`.nvmrc`; `nvm use` picks it up).

If the shell cannot find `cargo` (`failed to run 'cargo metadata'`), run
`. "$HOME/.cargo/env"` first.

```sh
cd desktop
npm install
npm run tauri dev   # real Bluetooth
npm run sim         # simulated phones
```

On macOS the terminal needs Bluetooth permission (System Settings > Privacy &
Security > Bluetooth). The database is `master.db` in the app data folder
(`~/Library/Application Support/dev.proximity.master/` on macOS).

The log is `logs/app.log` in the same folder, at most 1 MB, in UTC. It shows
each status write and its result, and never the ID of an unregistered phone.

The Bluetooth library keeps every device it hears, so its list is cleared every
hour, or sooner at the number set as **Nearby devices kept in memory** on
Settings (5000 by default, applied after a restart). It counts devices of any
kind, not users, and phones are found again at once. To check this in
a development build, run `PROXIMITY_CLEAR_SECONDS=30 npm run tauri dev`.

### With the simulator

1. On **Users**, add a name. A QR code appears for 2 minutes.
2. Choose **Scan with a simulated phone**. A 6-digit number appears.
3. Choose **Matches**. (The simulated phone's number is on **Simulator**, which
   the dialog covers; a real phone shows it on its own screen.)
4. **Live** shows the user as Present after a few seconds.
5. On **Simulator**, change the signal, silence the phone, give it a wrong code
   or a slow clock, copy its broadcast, or turn Bluetooth off.

Simulated data is kept in a `simulator` folder inside the app data folder, so it
never mixes with real history. The simulator exists in development builds only.

## Testing with a real phone

Stop the command-line scanner first. Install the version 2 phone app, and read
the warning under **Protocol version 2** about the database.

1. Run `npm run tauri dev`. No warning banner should show.
2. On **Users**, add a name and scan the QR code with the phone. Expected: the
   same 6-digit number on the phone and on this screen.
3. Choose **Matches**. Expected: the app says the user is registered, and the
   phone shows "Registered".
4. **Live** shows Present. If it stays Away, compare the signal there with
   **Enter signal** on Settings (-70 dBm) and lower that setting if needed.
5. Carry the phone out of range for five minutes, then come back. Expected:
   **History** shows two visits.
6. **Re-register** the user and scan the new code, then choose **Does not
   match**. Expected: the old registration keeps working.
7. **Block now** on Users, keeping the phone nearby. Expected: the phone says it
   is no longer registered, and Alerts shows a blacklisted phone heard.
8. Turn the Mac's Bluetooth off, then on. Expected: a banner appears, then goes.

If something differs, send back `logs/app.log` and what both screens show.

## Tests

```sh
(cd src-tauri && cargo test)
npm run check && npm test
```

## Day and night mode

The app follows the system's light or dark setting until the button at the top
right is used. The choice is then remembered in the webview's local storage, not
in the database, and also applies to the title bar. All sizes are in `rem`, so
the root font size in `src/app.css` scales the whole UI.

## The tray and quitting

- Closing the window hides it and scanning continues. **Open** in the tray menu,
  opening the app again, or a click on the Dock icon brings it back. Where no
  tray can be made (some Linux desktops), closing minimises instead.
- **Quit** records `scan_stopped`. If the app is killed, or that cannot be
  saved, the next start records it at the last time the app was known alive.
- On macOS the app asks not to be napped. The computer may still sleep, which
  interrupts any visit.

## Checking milestone 3 by hand

1. Start the app and check there is an icon in the menu bar with Open and Quit.
2. Close the window, then choose **Open**: the window returns.
3. Register a simulated phone, then let the Mac sleep for a minute. After waking,
   **History** should show that visit as Interrupted and a new one as Here now.
4. Choose **Quit**, start again: the last visit is Interrupted.

## Renaming the app

Edit `branding.json`, and set `productName` in `src-tauri/tauri.conf.json` to
the same `appName`; a test fails if they differ. Existing data is kept: the
bundle identifier and database name do not change.

## Not done yet

- **Windows has not been built or run.** Its code has only been type-checked
  from a Mac. See the test below.
- The hardware tests are not finished (see **Protocol version 2**).
- The built 0.2.0 Mac app has not been opened and tried by a person.
- Linux is left out for now, by the owner's decision.

## Building

Build each installer on its own operating system. Supported: macOS (Apple
Silicon) and Windows 10 or later.

```sh
npm install
scripts/build-release.sh   # macOS; leaves your folder names out of the app
```

On Windows, use `npm run tauri build`; the script has not been tried there.

The results are in `src-tauri/target/release/bundle/`.

- **macOS:** `Sentinel.app` and a `.dmg`, signed ad hoc and not notarised. On
  another Mac, Gatekeeper asks for confirmation under Privacy & Security. The
  app asks for Bluetooth permission the first time.
- **Windows:** install Rust (MSVC toolchain), Node 22.12 or later and the
  Visual Studio C++ Build Tools first. The installers carry the WebView2
  runtime, so installing needs no internet, at the cost of about 130 MB more.

## Testing on Windows

Needs a Windows 10 or later PC with Bluetooth Low Energy. The app must be built
for the PC's own processor type: on an ARM PC, an x64 build is likely to find no
Bluetooth adapter
([Microsoft](https://learn.microsoft.com/en-us/uwp/api/windows.devices.bluetooth.bluetoothadapter.getradioasync)). Build as above, or run
`npm run tauri dev`. Then follow **Testing with a real phone**, and also:

- Check that **Live** stays Present for several minutes while the phone sits
  still. This is the part that differs most from the Mac.
- If a status does not reach the phone, the log shows how long each step took.
  A write is given 8 seconds.
- Sleep is not tested, by the owner's decision. Windows might stop delivering
  advertisements after waking without saying so; if everyone stays Away after a
  sleep, restart the app and send the log.
- Send back `%APPDATA%\dev.proximity.master\logs\app.log` and any build errors.

On Windows the scanner is Windows' own (`transport/ble/windows_scan.rs`), by the
owner's decision, because `btleplug` reports a phone's ID there only once. It
keeps no device list, so **Nearby devices kept in memory** has little effect.

## Milestone 1

| Module | What it does |
|---|---|
| `protocol` | Frames, QR payload and status bytes |
| `store` | SQLite schema, migrations and the queries for the screens |
| `engine` | Registration, presence, conflicts, blacklist, sleep and crash handling, and which status to send |
| `transport` | The interface, real Bluetooth (`ble`) and the simulator (debug builds only) |

Acceptance tests 1 to 14 of the spec are automated.

### Decisions

- The same frame within 100 ms counts once, whatever its RSSI. On macOS most
  advertisements are reported twice, which would otherwise let two readings
  pass for three or more.
- A sighting more than 10 s from the present is ignored: it waited in a queue,
  for example through a sleep or a clock change.
- A clock set back more than 5 s interrupts scanning (added to spec section 9
  by the project owner's decision). The visit ends at `last_alive_at`, which is
  saved with every entry, so it never ends before it began.
- `cargo test --release` does not compile, because the simulator exists only in
  debug builds. Use `cargo test`.
- `last_alive_at` is saved with every `enter` and `leave` as well as every
  10 s, so a crash just after an entry cannot end the visit before it began.
- A visit ends at the next matching event in the order written, not by time.
- If a period is long enough but has fewer than 3 readings, the engine keeps
  waiting until a third arrives or the signal drops out.
- The engine also holds the retry timing for status writes (spec section 10);
  connecting is still milestone 5.
- The scanner now depends on the app crate for `protocol`.

### Smoothing window: 7 s

The project owner changed it from 5 s on 2026-12-30, in spec section 9. The
S24 is heard in bursts about 6 s apart, which kept cancelling pending entries.
Replaying the strong-signal logs, with listening started at 624 moments:

| Window | Time to "present": median | 9 in 10 within | Worst |
|---|---|---|---|
| 5 s | 13 s | 32 s | 81 s |
| 7 s | 9 s | 12 s | 64 s |
| 10 s | 9 s | 12 s | 64 s |

These are replays of one phone on one Mac, not a live test.

**Milestone 0 status: not passed. The long locked-phone run was dropped by the
project owner on 2026-12-30**, as this is a small prototype. It is unknown
whether the phone keeps broadcasting through a long lock. If visits end while
a phone is sitting still nearby, check this first. Run B below is kept in case
it is wanted later.

## Progress on 2026-12-29 (Galaxy S24 and M2 Mac)

| Check | Result so far |
|---|---|
| Status written while locked | Four writes logged by the phone with `locked=true screenOn=false` |
| Broadcasting after a connection ends | Heard again after each of those writes, in 0.1 to 3.9 s |
| RSSI at 1 m | Median -69 and -72 dBm (two runs) |
| RSSI across the room | Median -73 dBm |
| RSSI in the next room | Median -87 dBm |
| Long locked run | Dropped. Partial runs of 18 and 9 minutes on earlier builds had no gap of 60 s or more |

Open items:

- The 1 m readings are at or below the default `enter_rssi` of -70. Calibration
  is put off until later.
- Agent reviews are put off until later.
- Most frames are logged twice, a few milliseconds apart. Cause not confirmed.
  Milestone 1 must not let this count twice towards the 3 readings for `enter`.
- A status write straight after another used to fail with `Device not found`.
  Fixed; later writes on the phone succeeded.
- Known scanner bug, not fixed: if an old Bluetooth ID is heard once while the
  phone changes to a new one, a later sighting can be reported as two
  transmitters, and `GAP CHECK` then says `run not valid`.

## Setup

- Rust, installed with [rustup](https://rustup.rs). If `cargo` is "not found",
  run `. "$HOME/.cargo/env"` in that terminal first.
- macOS: the terminal you run from needs Bluetooth permission, under
  System Settings > Privacy & Security > Bluetooth. Run it from Terminal.app and
  allow the prompt. A terminal that cannot ask may be killed with `abort`.

```sh
cd desktop/feasibility
cargo test
cargo build --release
```

## Using the scanner

```sh
./target/release/proximity-feasibility [--device <12 hex>] [--log <file>]
```

It prints every valid frame and writes the same lines to a log file
(`scan-<time>.log` by default). Times are UTC, so they end in `Z`.

| Type | What it does |
|---|---|
| `active`, `conflict`, `replaced` | Writes that status to the phone heard most recently |
| `mark 1m` | Records signal strength for 30 s under the label `1m` |
| `summary` | Longest gap and gap count so far |
| `quit` or Ctrl-C | Prints the summary and stops |

The summary ends with a `GAP CHECK` line for each phone. It covers only the
1-hour gap requirement, not the rest of milestone 0: `met`, `NOT met`, `not
shown` (shorter than 60 min), or `run not valid` (the Mac slept, or two
transmitters sent the same ID).

The frames scroll quickly. Just type the command and press Return.

## Milestone 0 hardware test

You need the Mac, the Samsung Galaxy S24 and the phone's feasibility build,
which broadcasts device ID `7f3c9a524b1e` and logs status writes. A generic BLE
tool advertising `e707f56e-117f-3c9a-524b-1ea1b2c3d400` can check gaps and
signal strength, but not that the phone app receives a status.

### Run A: signal strength and status (about 10 minutes)

1. Start the phone broadcasting, then lock it.
2. On the Mac:

   ```sh
   cd desktop/feasibility
   ./target/release/proximity-feasibility --device 7f3c9a524b1e --log run-a.log
   ```

   Expected: lines such as
   `... device=7f3c9a524b1e instance=xxxxxxxx rssi=-55 dBm`.
3. Put the locked phone 1 m from the Mac. Type `mark 1m` and wait for the
   `MARK 1m` result line (30 s). Keep your body out of the way.
4. Repeat across the room (`mark room`) and in the next room with the door
   closed (`mark next-room`). Carry the phone the way you normally would, the
   same way each time.
5. Bring it back near the Mac. With it still locked, type `active`, wait for the
   result line, then `conflict`, then `replaced`, then `active`.

   Expected each time: `written and acknowledged`, then
   `first sighting after the status write: N s`.
6. Type `quit`. Check that the phone's log shows four writes with matching times.

### Run B: 1 hour locked

The specs say 3 hours. The project owner reduced this to 1 hour on 2026-12-30.

Do this as a separate run so that moving around in run A does not affect it.

Nothing else may broadcast the test ID during the run, including nRF Connect on
any device. It would fill the phone's gaps.

1. Plug the Mac into power and leave the lid open.
2. Charge the phone first, then **unplug it**, start broadcasting, lock it and
   leave it still, within range.
3. On the Mac (`caffeinate` stops it sleeping):

   ```sh
   (sleep 3900; echo replaced; sleep 30; echo quit) | caffeinate -i -s ./target/release/proximity-feasibility --device 7f3c9a524b1e --log run-b.log
   ```

4. Leave both alone. After 65 minutes the command writes `replaced` (a write
   after a long lock), prints the summary and stops.

Expected: `GAP CHECK ...: met`, and `scan stopped` as the last line.

### Send back

- `run-a.log` and `run-b.log`
- The phone's status log
- The phone's Android version, its battery setting for the app, and anything you
  touched during run B

### If there is a gap

Every minute the log has a `scanner alive` line. It counts advertisement events
from all nearby devices (counted only, never identified).

- Count above zero during the gap: the Mac was receiving, so look at the phone.
- Count zero, or a `this computer was asleep` warning: the Mac may be at fault.
  Repeat the run.

## Notes and decisions

- The scanner is a separate crate. It uses `protocol` from the app crate.
- A sighting comes only from a CoreBluetooth advertisement event that carried
  the frame. RSSI `127` ("not available") is dropped.
- The status write is limited to 10 s: 8 s to connect and write, 2 s to
  disconnect.
- `--device` hides other phones that use this system. Frames that are not
  identity frames are never printed or logged.
- Only macOS has been tried. On Linux and Windows, `btleplug`'s advertisement
  and RSSI behaviour still has to be checked (spec section 6).
