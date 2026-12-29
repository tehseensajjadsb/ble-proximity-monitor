# Desktop app specification (the "master")

| | |
|---|---|
| Working name | Sentinel (may change, see section 2) |
| Subtitle | A Bluetooth Low Energy Proximity Logging System |
| Counterpart | Android phone app, working name Beacon, specified in `mobile-spec.md` |
| Spec version | 1.0, 2026-12-29 |
| Stage | Prototype |

This file is self-contained. You do not need the mobile spec to build the desktop app.

In this document, **must** is a requirement and **should** is a strong preference. If a requirement turns out to be impossible or wrong, stop and report it. Do not work around it silently.

## 1. What the system does

People register their Android phone with this desktop app. Each phone then broadcasts a unique ID over Bluetooth Low Energy (BLE). The desktop app listens, decides when a registered phone comes near or leaves, and keeps a permanent history.

The desktop app is the source of truth. It owns users, IDs, conflicts, the blacklist, settings and history.

### In scope for version 1

- macOS, Windows and Linux, installed on one laptop
- Registration by QR code
- Live view, history view, alerts and settings
- Conflict detection and blacklisting
- Sending a status back to the phone

### Out of scope for version 1

Do not build these:

- iPhone support
- A shared server or several laptops sharing data
- Shared secrets, rotating codes or any authentication
- Desktop notifications on enter or leave
- Automatic deletion of history, data export, or deleting users
- Tracking phones that are not registered

## 2. Names must be replaceable

"Sentinel" and "Beacon" are working names. Renaming either app must need edits to configuration only.

- Create `branding.json` at the repository root:

```json
{
  "appName": "Sentinel",
  "counterpartName": "Beacon",
  "subtitle": "A Bluetooth Low Energy Proximity Logging System"
}
```

- All user-visible names, in the UI, tray and window title, must come from this file.
- `productName` in `tauri.conf.json` must equal `appName`. Add a test that fails if they differ.
- Permission text must avoid the name, for example "This app uses Bluetooth to detect registered phones nearby."
- These must use neutral identifiers and must **not** change on a rename, so existing data survives:

| Item | Value |
|---|---|
| Bundle identifier | `dev.proximity.master` |
| Rust crate | `proximity-master` |
| Database file | `master.db` |

- Do not use either working name in code identifiers, table names, log targets or the protocol.
- Add a test or CI check that searches the source for both working names and fails if they appear outside `branding.json`, `tauri.conf.json` and documentation.

## 3. Technology

| Part | Choice |
|---|---|
| Shell | Tauri 2 |
| Core | Rust, async with Tokio |
| Bluetooth | `btleplug` (0.12 or later). On Windows, scanning uses Windows' own advertisement watcher, because `btleplug` reports a phone's service UUID there only once |
| Database | SQLite through `rusqlite` with the `bundled` feature |
| Frontend | Svelte with TypeScript |

Use current stable versions and commit the lock files. The app must work with no internet connection.

<!-- PROTOCOL-START -->
## 4. Bluetooth protocol, version 1

This section is identical in both specs. Do not change it in one place only. A change needs a new protocol version and an update to both files.

### 4.1 Roles

- The **phone** broadcasts its identity, and hosts a small GATT server that accepts a status.
- The **master** scans, and connects briefly to write a status.
- There is no pairing or bonding.

### 4.2 Constants

| Name | Value |
|---|---|
| `FRAME_PREFIX` | `e707f56e` (4 bytes) |
| `FRAME_VERSION_TYPE` | `11` (1 byte: high 4 bits are version 1, low 4 bits are type 1, "phone identity") |
| `STATUS_SERVICE_UUID` | `bd849a75-c99f-4a29-93ce-c2c4a7da3490` |
| `STATUS_CHARACTERISTIC_UUID` | `08c26f35-1c06-446c-b461-0c3fe8ad2e3c` |

### 4.3 Identity frame (phone to master)

The frame is 16 bytes, broadcast as one 128-bit service UUID.

| Bytes | Field | Meaning |
|---|---|---|
| 0-3 | Prefix | `FRAME_PREFIX` |
| 4 | Version and type | `FRAME_VERSION_TYPE` |
| 5-10 | Device ID | 6 random bytes, issued by the master in the QR code |
| 11-14 | Instance ID | 4 random bytes, created by the phone app once per install |
| 15 | Flags | Send `00`. The receiver must ignore the value. |

**Byte order:** byte 0 is the first pair of hex digits in the UUID's normal text form. The operating system reverses the bytes on air. Do not reverse them yourself.

**Test vectors.** Both apps must have unit tests for all three:

| Device ID | Instance ID | Service UUID |
|---|---|---|
| `7f3c9a524b1e` | `a1b2c3d4` | `e707f56e-117f-3c9a-524b-1ea1b2c3d400` |
| `7f3c9a524b1e` | `0badf00d` | `e707f56e-117f-3c9a-524b-1e0badf00d00` |
| `000000000001` | `ffffffff` | `e707f56e-1100-0000-0000-01ffffffff00` |

The result is not a standards-compliant random UUID. Do not validate its version or variant bits.

**Advertisement rules:**

- Connectable legacy advertising, containing the identity frame UUID.
- Do not include the device name, manufacturer data, service data or `STATUS_SERVICE_UUID`. The space is limited to 31 bytes.

### 4.4 QR code (master to phone)

The QR code contains UTF-8 JSON:

```json
{ "v": 1, "id": "7f3c9a524b1e" }
```

- `v` must be the number 1.
- `id` is the device ID: exactly 12 lowercase hex characters.
- The phone ignores unknown fields, and rejects any other `v` or a malformed `id`.

### 4.5 Status (master to phone)

The phone hosts `STATUS_SERVICE_UUID` with one characteristic, `STATUS_CHARACTERISTIC_UUID`. It supports write with response, and needs no encryption or pairing.

The value is exactly 2 bytes:

| Byte | Field | Values |
|---|---|---|
| 0 | Version | `01` |
| 1 | Status | `01` active, `02` conflict, `03` replaced |

- A wrong length is rejected with GATT error `0x0D` (invalid attribute length).
- An unknown version or status is acknowledged and ignored.
- Writing the same status again is harmless.

| Status | Meaning |
|---|---|
| Active | Registered and working |
| Conflict | Another phone is using the same ID. Neither is logged. |
| Replaced | This ID is blacklisted. The phone needs a new QR code. |

The phone must keep broadcasting in every status, or the master cannot reach it to send an update.

### 4.6 Known limitations

- IDs are broadcast openly, so someone nearby can copy one.
- Status writes are not authenticated, so someone nearby can send a false status. This only affects what the phone displays.
- Version 1 must not be used for access control, unlocking or proof of attendance.
<!-- PROTOCOL-END -->

## 5. Architecture

Keep Bluetooth separate from the business rules. If iPhone support is added later, only the Bluetooth part should need replacing.

```
Bluetooth transport  -->  Sighting  -->  Engine  -->  Database
        ^                                  |  \
        |                                  |   -->  UI events
        +-----------  SendStatus  ---------+
```

| Module | Responsibility |
|---|---|
| `protocol` | Encode and decode frames, QR payloads and status values. No I/O. |
| `transport` | A trait that emits sightings and adapter state, and sends a status to a phone |
| `transport::ble` | The real implementation, using `btleplug`; on Windows it scans with the `windows` crate |
| `transport::sim` | A simulated implementation for tests and UI work |
| `engine` | Registration, presence, conflicts and blacklist. No Bluetooth or UI code. |
| `store` | SQLite access and migrations |
| `commands` | Tauri commands and events |

A **sighting** contains the device ID, instance ID, RSSI in dBm, time, and a transport handle for connecting back.

The engine must take the time from an injected clock, so tests can run without waiting.

The simulator must be available in development builds. It must be able to add phones, change their RSSI, make them go silent, and create a duplicate, so the whole app can be built and tested without a phone.

## 6. Scanning

- Scan continuously with an **empty** filter. The identity UUID differs per phone, so filter in code after receiving.
- Check every service UUID in an advertisement. Ignore any without the right prefix and version.
- Create a sighting only from a **fresh advertisement event with an RSSI value**. Never create one by polling the library's list of known devices, because operating systems cache old entries.
- Do not identify a phone by its Bluetooth address. Android changes it regularly, and macOS hides it.
- Confirm that `btleplug` reports repeated advertisements on each OS, not only the first. Presence depends on this.
- Ignore valid frames with an unknown device ID. Write a debug log line, and store nothing.
- Scanning runs in Rust and must continue when the window is closed.

## 7. Registration

1. The operator adds a user by name, or selects an existing user and clicks **Re-register**.
2. The app generates a 6-byte device ID with a secure random generator, checks that it has never been used, and stores it as `pending`.
3. The app shows the QR code with a 2-minute countdown and a cancel button.
4. On the first sighting of that ID, at any signal strength, one database transaction must:
   - set the new device to `active` and lock it to that instance ID
   - set the user's previous live device, if any, to `blacklisted`
   - write the `registered` event, and a `blacklisted` event for the old device
5. The app sends `active` to the phone and shows a success message.

Rules:

- If the 2 minutes run out or the operator cancels, delete the pending row. The previous device keeps working.
- Delete leftover pending rows when the app starts.
- A new user whose registration fails stays in the list, marked "No phone".
- Allow only one registration at a time.
- Each user has at most one live phone.
- A reinstall or a new phone always needs a new registration. There is no way to reuse an ID.

## 8. Conflicts and blacklist

### Conflict

- An active device is locked to one instance ID. If a sighting has the same device ID and a **different** instance ID, set the device to `conflict`.
- This applies whether both phones are nearby or the second appears days later.
- While in conflict, log no enter or leave events for that device, and send `conflict` to every instance heard.
- Write one `conflict` event when it starts, not one per sighting.
- If the user was present, the visit ends at that moment.
- Highlight the user clearly in the live view and in alerts.
- The only way to clear a conflict is to re-register, which blacklists the ID.

### Blacklist

- Blacklisting is permanent. An ID is never reissued.
- **Block now** blacklists a user's current ID immediately, for a lost phone. Ask for confirmation first.
- If the user was present, the visit ends at that moment.
- When a blacklisted ID is heard, send `replaced`, highlight it in alerts, and never log it as present.
- Write a `blacklisted_seen` event on the first sighting, and again only after the ID has been silent for 10 minutes.

## 9. Presence

### Settings

| Key | Default | Allowed |
|---|---|---|
| `enter_rssi` | -70 dBm | -100 to -20 |
| `enter_seconds` | 5 | 1 to 60 |
| `leave_rssi` | -80 dBm | -100 to -20 |
| `leave_seconds` | 60 | 5 to 3600 |

`leave_rssi` must be lower than `enter_rssi`. Reject any other combination with a clear message, and save all four values together.

Changes must apply immediately, without restarting the app or the scan, and without ending current visits.

### Rules

Evaluate each active device on every sighting and once per second.

- **Smoothed RSSI** is the mean of the readings from the last 7 seconds. With no readings in that time, there is no value.
- **When away:**
  - Start a candidate period when smoothed RSSI is at or above `enter_rssi`.
  - Cancel it if the value falls below `enter_rssi` or disappears.
  - After `enter_seconds`, with at least 3 readings in the period, mark the user present.
  - The `enter` time is the **start** of the candidate period.
- **When present:**
  - Remember the last sighting at which smoothed RSSI was at or above `leave_rssi`.
  - After `leave_seconds` without another, mark the user away.
  - The `leave` time is that **last in-range sighting**, not the time of the decision.

RSSI is signal strength, not distance. The UI must show dBm and must not convert it to metres.

### Interruptions

- Write `scan_started` when scanning begins, and `scan_stopped` when it ends because of a quit, Bluetooth being turned off, or an adapter error.
- Save `last_alive_at` every 10 seconds while scanning.
- **Sleep:** if the wall clock jumps forward more than 15 seconds between one-second ticks, write `scan_stopped` at `last_alive_at` and `scan_started` at the current time.
- **Clock set back:** if the wall clock jumps backwards more than 5 seconds, write `scan_stopped` at `last_alive_at` and `scan_started` at the current time.
- **Crash:** if the app starts and the latest scan event is `scan_started`, write `scan_stopped` at `last_alive_at`.
- After any interruption, treat everyone as away. A user who is still nearby starts a new visit.
- Restart scanning automatically when Bluetooth returns.
- On macOS, prevent App Nap from throttling the app while its window is hidden.

## 10. Sending a status

- The engine decides which status each instance should have. The transport delivers it.
- Send when an instance is heard and its last delivered status differs from the wanted one.
- Keep delivery records in memory only. Sending once more after a restart is harmless.
- Steps: connect, discover services, write with response, disconnect.
- Make one connection at a time, with a 10-second timeout for the whole operation.
- On failure, retry after 5, 10, 30 and then every 60 seconds, only while the phone is still being heard.
- A failed delivery must never affect logging.
- Scanning must continue, or resume straight after the connection ends.

## 11. Database

Turn on foreign keys and WAL mode. Track migrations with `PRAGMA user_version`. Store the file in the app data folder. All times are UTC in ISO 8601 with milliseconds, such as `2026-12-29T17:48:00.000Z`.

```sql
CREATE TABLE users (
  id          TEXT PRIMARY KEY,        -- UUID
  name        TEXT NOT NULL,
  created_at  TEXT NOT NULL
);

CREATE TABLE devices (
  id              TEXT PRIMARY KEY,    -- device ID, 12 hex characters
  user_id         TEXT NOT NULL REFERENCES users(id),
  instance_id     TEXT,                -- 8 hex characters, set when first heard
  status          TEXT NOT NULL CHECK (status IN ('pending','active','conflict','blacklisted')),
  created_at      TEXT NOT NULL,
  blacklisted_at  TEXT,
  last_seen_at    TEXT                 -- update at most every 10 seconds
);

-- one live phone per user
CREATE UNIQUE INDEX one_live_device ON devices(user_id)
  WHERE status IN ('active','conflict');

CREATE TABLE events (
  id         TEXT PRIMARY KEY,         -- UUID
  device_id  TEXT REFERENCES devices(id),  -- NULL for scan events
  type       TEXT NOT NULL CHECK (type IN (
               'registered','enter','leave','conflict',
               'blacklisted','blacklisted_seen',
               'scan_started','scan_stopped')),
  rssi       INTEGER,                  -- smoothed value where relevant
  at         TEXT NOT NULL
);

CREATE INDEX events_by_time ON events(at);
CREATE INDEX events_by_device ON events(device_id, at);

CREATE TABLE settings (
  key         TEXT PRIMARY KEY,
  value       TEXT NOT NULL,
  updated_at  TEXT NOT NULL
);

CREATE TABLE app_state (
  key    TEXT PRIMARY KEY,             -- for example last_alive_at
  value  TEXT NOT NULL
);
```

Events are never changed or deleted. UUID keys and UTC times are deliberate, so a shared server can be added later without collisions.

## 12. User interface

### Live

- One row per user: name, state, smoothed dBm, and time last heard.
- States: Present, Away, Conflict, No phone.
- Conflicts appear at the top and are highlighted with text and an icon, not colour alone.
- A visible banner when Bluetooth is off, permission is missing, or scanning has stopped.

### History

One row per visit, newest first, built from events:

| Column | Content |
|---|---|
| User | Name |
| Entered | Local time |
| Left | Local time, or "-" if still present |
| Duration | Hours and minutes, still counting if present |
| Status | Complete, Here now or Interrupted |

- A visit starts at `enter`. It ends at the next `leave` for that device (Complete), or at the next `scan_stopped`, `conflict` or `blacklisted` (Interrupted).
- Filter by user and by date range, using the laptop's time zone.
- Load in pages, so a long history stays fast.
- History belongs to the user and continues across phones.

### Users

Add, rename, re-register and block now. Show each user's current and past IDs.

### Alerts

List conflicts and blacklisted phones that were heard, with times.

### Settings

- The four values from section 9, with the allowed ranges.
- A live dBm reading for each registered phone beside them, for calibration.

### Tray

- Closing the window hides it. Scanning continues.
- The tray menu has Open and Quit. Quit writes `scan_stopped`.
- Allow only one running copy of the app. Opening it again shows the existing window.

## 13. Platform notes

| OS | Notes |
|---|---|
| macOS | Add `NSBluetoothAlwaysUsageDescription` to `Info.plist`. In development, the terminal that starts the app needs Bluetooth permission. This is the main development platform (Apple Silicon). |
| Windows | Windows 10 or later |
| Linux | Needs BlueZ. Other programs can affect scan filters, so always filter in code. Tray support varies by desktop, so if there is no tray, closing the window should minimise it. |

Build each installer on its own OS. Code signing is not needed for version 1.

## 14. Order of work

### Milestone 0: feasibility test

Do this first. Build a small command-line scanner in Rust with `btleplug` that:

- prints the time, device ID, instance ID and RSSI for each valid frame
- reports the longest gap between sightings
- can connect and write a given status

A person runs it with a real phone. The test phone is a Samsung Galaxy S24.

| Check | Pass |
|---|---|
| Phone locked for at least 3 hours, within range | No gap of 60 seconds or more |
| Status written while the phone is locked | Received by the phone |
| RSSI at 1 m, across a room and in the next room | Recorded, to confirm or adjust the defaults |

You cannot run this without hardware. Provide the tool and instructions, and continue with milestones 1 to 3 using the simulator. **Do not report milestone 0 as passed until a person confirms it.** If it fails, stop and report before doing more Bluetooth work.

### Later milestones

1. `protocol`, `store` and `engine`, with tests using the simulator
2. UI for all five screens, running on the simulator
3. Tray, single instance, interruptions
4. Real Bluetooth scanning and registration
5. Sending a status to the phone
6. Checks on macOS, then Windows and Linux

## 15. Acceptance tests

Automate 1 to 14 with the simulator and a fake clock.

1. All three frame test vectors pass in both directions.
2. UUIDs with a wrong prefix or version are ignored.
3. A registration completes on first sighting and locks the instance ID.
4. A registration that times out leaves the previous device active.
5. Re-registering activates the new ID and blacklists the old one in one transaction.
6. A second instance ID puts the device in conflict and stops logging, including when it first appears days later.
7. Re-registering clears a conflict.
8. A blacklisted phone is never logged as present, and `blacklisted_seen` follows the 10-minute rule.
9. A phone hovering between -70 and -80 dBm does not flicker between present and away.
10. The `leave` time is the last in-range sighting.
11. Changing a setting takes effect without a restart. Invalid combinations are rejected.
12. Sleep and crash both produce an Interrupted visit with a sensible end time.
13. History continues for a user across two phones.
14. Changing `branding.json` and `productName` renames the app everywhere, and existing data still loads.
15. With a real phone: register, walk away, return, and see two visits.
16. With two real phones sharing an ID: both show the conflict.

## 16. Definition of done

- All automated tests pass, and items 15 and 16 have been confirmed by a person.
- The README covers setup, running with the simulator, building on each OS, and renaming the app.
- Known problems and any departures from this spec are listed in the README.
