# Desktop app

Only milestone 0 exists so far: a command-line scanner in `feasibility/` that
tests whether the Mac can reliably hear the phone. The app itself is not built.

**Milestone 0 status: not passed.** The 3-hour locked-phone run has not finished.

## Progress on 2026-12-29 (Galaxy S24 and M2 Mac)

| Check | Result so far |
|---|---|
| Status written while locked | Four writes logged by the phone with `locked=true screenOn=false` |
| Broadcasting after a connection ends | Heard again after each of those writes, in 0.1 to 3.9 s |
| RSSI at 1 m | Median -69 and -72 dBm (two runs) |
| RSSI across the room | Median -73 dBm |
| RSSI in the next room | Median -87 dBm |
| Locked for 3 hours | Run B started 18:46 UTC; result not yet known |

Open items:

- The 1 m readings are at or below the default `enter_rssi` of -70. Calibration
  is put off until later.
- Agent reviews are put off until later.
- Most frames are logged twice, a few milliseconds apart. Cause not confirmed.
  Milestone 1 must not let this count twice towards the 3 readings for `enter`.
- A status write straight after another used to fail with `Device not found`.
  Fixed, but not yet retried on the phone.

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
3-hour gap requirement, not the rest of milestone 0: `met`, `NOT met`, `not
shown` (shorter than 180 min), or `run not valid` (the Mac slept, or two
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

### Run B: 3 hours locked

Do this as a separate run so that moving around in run A does not affect it.

Nothing else may broadcast the test ID during the run, including nRF Connect on
any device. It would fill the phone's gaps.

1. Plug the Mac into power and leave the lid open.
2. Charge the phone first, then **unplug it**, start broadcasting, lock it and
   leave it still, within range.
3. On the Mac (`caffeinate` stops it sleeping):

   ```sh
   caffeinate -i -s ./target/release/proximity-feasibility --device 7f3c9a524b1e --log run-b.log
   ```

4. Leave both alone for at least 3 hours 5 minutes.
5. Without unlocking or moving the phone, type `replaced`, wait for the result,
   then `quit`. This checks a write after a long lock.

Expected: `GAP CHECK ...: met`, and `scan stopped` as the last line.

The run started on 2026-12-29 at 18:46 UTC uses an earlier build with no `GAP
CHECK` line. For that run, check by hand: `observed` at least 180 min, `gaps of
60 s or more: 0`, no `asleep` warning, `scan stopped` at the end, and no other
device broadcasting the test ID.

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

- The scanner is a separate crate so it can be built without the app. Its
  `protocol.rs` is written to move into the app in milestone 1.
- A sighting comes only from a CoreBluetooth advertisement event that carried
  the frame. RSSI `127` ("not available") is dropped.
- The status write is limited to 10 s: 8 s to connect and write, 2 s to
  disconnect.
- `--device` hides other phones that use this system. Frames that are not
  identity frames are never printed or logged.
- Only macOS has been tried. On Linux and Windows, `btleplug`'s advertisement
  and RSSI behaviour still has to be checked (spec section 6).
