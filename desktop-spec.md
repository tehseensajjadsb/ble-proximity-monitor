# Desktop app specification (the "master")

| | |
|---|---|
| Working name | Sentinel (may change, see section 2) |
| Subtitle | A Bluetooth Low Energy Proximity Logging System |
| Counterpart | Android phone app, working name Beacon, specified in `mobile-spec.md` |
| Spec version | 2.0, 2026-12-30 |
| Stage | Prototype |

This file is self-contained. You do not need the mobile spec to build the desktop app.

In this document, **must** is a requirement and **should** is a strong preference. If a requirement turns out to be impossible or wrong, stop and report it. Do not work around it silently.

## 1. What the system does

People register their Android phone with this desktop app. Each phone then broadcasts a unique ID over Bluetooth Low Energy (BLE). The desktop app listens, decides when a registered phone comes near or leaves, and keeps a permanent history.

The desktop app is the source of truth. It owns users, IDs, keys, the blacklist, settings and history.

### In scope for version 1

- macOS, Windows and Linux, installed on one laptop
- Registration by QR code
- Live view, history view, alerts and settings
- Authenticated registration and broadcasts (section 4), and blacklisting
- At least 1000 registered phones in the same room
- Sending a status back to the phone

### Out of scope for version 1

Do not build these:

- iPhone support
- A shared server or several laptops sharing data
- Any authentication beyond section 4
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
## 4. Bluetooth protocol, version 2

This section is identical in both specs. Do not change it in one place only. A change needs a new protocol version and an update to both files. Version 2 was approved by the project owner on 2026-12-30 and replaces version 1, which is no longer accepted.

### 4.1 Roles

- The **phone** broadcasts its identity, and hosts a small GATT server for registration and status.
- The **master** scans, and connects briefly to register a phone or write a status.
- There is no Bluetooth pairing or bonding. "Pairing" below means this protocol's own key exchange.

### 4.2 Constants and notation

| Name | Value |
|---|---|
| `FRAME_PREFIX` | `e707f56e` (unchanged) |
| Frame type, identity | `21` |
| Frame type, pairing | `22` |
| `STATUS_SERVICE_UUID` | `bd849a75-c99f-4a29-93ce-c2c4a7da3490` (unchanged) |
| `STATUS_CHARACTERISTIC_UUID` | `08c26f35-1c06-446c-b461-0c3fe8ad2e3c` (unchanged) |
| `PAIR_CHARACTERISTIC_UUID` | `5a0c4c1e-7d0b-4c55-9d0e-3f1b6a2f8e47` (new, same service) |

- `HMAC` is HMAC-SHA256. `[n]` means the first n bytes. `|` joins bytes. Quoted text is ASCII with no terminator.
- Integers are big-endian. `ID` is the 6 raw bytes of the device ID.
- Public keys are P-256 points written as X then Y, 64 bytes, without the `04` prefix. Each side must reject a point that is not on the curve.
- Compare tags and codes in constant time.

### 4.3 Frames (phone to master)

Both frames are 16 bytes, sent as one 128-bit service UUID, broadcast as described below.

| Bytes | Identity frame | Pairing frame |
|---|---|---|
| 0-3 | Prefix | Prefix |
| 4 | `21` | `22` |
| 5-10 | Device ID | Device ID |
| 11-15 | `HMAC(K_adv, "proximity/2 adv" \| ID \| slot)[5]` | `C[5]`, see section 4.5 |

`slot` is the UTC Unix time in seconds divided by 900, rounded down, as 4 bytes.

**Byte order:** byte 0 is the first pair of hex digits in the UUID's normal text form. The operating system reverses the bytes on air. Do not reverse them yourself. Do not validate the UUID's version or variant bits.

**Advertisement rules:**

- Connectable legacy advertising, containing one frame UUID, every 1 second.
- Do not include the device name, manufacturer data, service data or `STATUS_SERVICE_UUID`. The space is limited to 31 bytes.
- The phone must keep broadcasting in every status, or the master cannot reach it.

**Master rules for an identity frame:**

1. Unknown device ID: ignore, store nothing.
2. Accept the code for the current slot, the one before or the one after.
3. Reject a slot older than the newest already accepted for that device. Save that slot in the database.
4. A frame with a wrong code never changes presence, status or history. It creates no conflict and no delivery record.
5. If a wrong code matches a slot within 24 hours either way, show "Phone clock is wrong" for that user, unless a valid code was heard in the last minute; then treat it as rule 6 does. Check this at most once a minute per device. A code from a slot that is not newer than the newest one accepted for that device is not a wrong clock. Treat it as rule 6 does.
6. If other wrong codes for one ID continue for a minute, write one alert, "Invalid broadcasts using this ID", at most every 10 minutes.
7. Cache the three valid codes per device, so that a sighting normally costs a comparison and not an HMAC.

### 4.4 QR code (master to phone)

The QR code contains UTF-8 JSON:

```json
{ "v": 2, "id": "7f3c9a524b1e", "s": "000102030405060708090a0b0c0d0e0f" }
```

`s` is `S`, 16 bytes from a secure random generator, as 32 lowercase hex characters. It is used once and never logged.

- `v` must be the number 2.
- `id` is the device ID: exactly 12 lowercase hex characters.
- The phone ignores unknown fields, and rejects any other `v`, or a malformed `id` or `s`.

### 4.5 Registration

The phone makes a new P-256 key pair and 16 random bytes `r` for each attempt, and computes `C = SHA256(PhonePub | r)`. It broadcasts the pairing frame. The desktop makes a new key pair for each attempt.

| Step | Who | What |
|---|---|---|
| 1 | Desktop | Hears a pairing frame for the pending ID and connects |
| 2 | Desktop reads | `C` (32 bytes). Its first 5 bytes must match the frame. |
| 3 | Desktop writes | `MasterPub \| HMAC(S, "proximity/2 master" \| ID \| C \| MasterPub)[16]` (80 bytes) |
| 4 | Phone | Checks the tag. If it is wrong: refuse, reveal nothing, start again with new keys. |
| 5 | Desktop reads | `PhonePub \| r \| HMAC(K_status, "proximity/2 phone" \| T)[16]` (96 bytes) |
| 6 | Desktop | Checks `C`, then the tag. If either is wrong: drop this phone and keep listening. |
| 7 | Both | Show the check number. The desktop disconnects. |
| 8 | Operator | Compares the two screens, then chooses **Matches** or **Does not match** |
| 9 | Desktop | On **Matches**: one transaction activates the device and blacklists the old one, then a signed `active` is sent |

Key derivation, on both sides:

```
Z      = the X coordinate of the ECDH result, 32 bytes
T      = ID | C | MasterPub | PhonePub | r
keys   = HKDF-SHA256(salt = S, input = Z, info = "proximity/2 keys" | T, length = 64)
K_adv  = keys[0..32]      K_status = keys[32..64]
check  = the first 8 bytes of HMAC(K_status, "proximity/2 check" | T), as a number, modulo 1000000, shown as 6 digits
```

Rules:

- The value read in step 5 is available only after a valid step 3, on the same connection. Before that, a read returns `C`.
- Values are longer than one default Bluetooth packet. The phone must support reads at an offset and prepared (long) writes on this characteristic only.
- **Does not match**, cancelling, or 2 minutes passing discards the ID, `S` and all keys. A new attempt needs a new QR code.
- The phone **keeps its old ID and keys** until it receives a valid signed `active` for the new one.
- Before step 7, a registration that is 3 minutes old is discarded.
- From step 7 the new ID and keys are saved, and are discarded only when a later scan also reaches step 7, or by the user cancelling. A timer never discards them. A later scan that fails before step 7 leaves them as they were.
- While both are held, the phone broadcasts the **new** ID if its scan is less than 3 minutes old, or it has no old ID, or its old ID has received a valid signed `replaced`. Otherwise it broadcasts the **old** ID. This is worked out from saved state, so that it survives a restart.
- The phone starts sending identity frames for the new ID at step 7. The desktop does not log them before step 9.
- `C` comes first so that an attacker in the middle cannot search for keys that give the same check number. Do not change the order.
- The phone answers step 3 once per attempt, across all connections. Any further write is refused and changes nothing.
- After step 7 the desktop accepts no other phone for that ID.
- A valid signed `replaced` for the new ID also makes it the current one, with the status `replaced`. The old ID and keys are then deleted.
- The phone reaches step 7 only when the last byte of the step 5 value has been read. If the connection ends before that, it starts again with new keys and a new pairing frame, while the scan is less than 3 minutes old.
- Scanning the code of the ID that is already pending starts a new attempt for it. The saved keys stay until that attempt reaches step 7.

### 4.6 Status (master to phone)

14 bytes, written with response:

| Bytes | Field |
|---|---|
| 0 | `02` |
| 1 | `01` active, `03` replaced. `02` is no longer used. |
| 2-5 | Counter |
| 6-13 | `HMAC(K_status, "proximity/2 status" \| ID \| bytes 0-5)[8]` |

- The desktop saves an increased counter **before** each send, including retries.
- The phone accepts only a correct tag and a counter higher than the last accepted one. It saves the counter with the status.
- A write with a wrong tag or an old counter is acknowledged and ignored, so that it tells an attacker nothing. A wrong length gets error `0x0D`.
- While the phone holds two IDs, it checks a status against the keys of both, whichever one it is broadcasting. If neither accepts it and one of the keys could not be used, it answers with error `0x0E`, so that the desktop tries again.
- The keys of a blacklisted device are kept, so that `replaced` can still be signed.

**Delivery:**

- Save each device's last delivered status in the database. Send only when the wanted one differs. A restart sends nothing.
- Order: a new registration first, then `replaced`, then everything else.
- After three failures in a row, try that phone at most every 10 minutes. Exception: for 10 minutes after **Matches**, retry the new ID's `active` and the old ID's `replaced` every 30 seconds.
- Send only in answer to a frame with a valid code. This also bounds the delivery records to registered devices.

| Status | Meaning |
|---|---|
| Active | Registered and working |
| Replaced | This ID is blacklisted. The phone needs a new QR code. |

### 4.7 Known limitations

- **Replay:** a copied broadcast works until its code expires: up to 30 minutes, or 45 if the phone's clock runs ahead.
- **Relay:** someone who forwards a real phone's broadcasts live to another place is not detected.
- **Lending:** a user can hand their phone to somebody else.
- **The laptop:** anyone who can read the desktop's database file can read the keys.
- **Tracking:** the device ID is still sent openly.
- **Jamming:** radio interference can still make phones seem away.

This system must not be used for access control, unlocking or proof of attendance.

### 4.8 Test vectors

Both apps must have unit tests for every value below, including rejection of each tag and code with one bit changed.

The key exchange code behind these was checked against a NIST P-256 vector and an RFC 5869 vector. The private keys are for tests only.

| Name | Value |
|---|---|
| ID | `7f3c9a524b1e` |
| S | `000102030405060708090a0b0c0d0e0f` |
| r | `101112131415161718191a1b1c1d1e1f` |
| phone_priv | `06c805fb5175e8f9625a037b6667056f01713403c17c4a48147ab6d0bb3d52a8` |
| phone_pub | `9685ee9bc7268d0bac1ce3551bbaf1bdac035cb1539a4add368051fec595d5040bd67bd1085b843ab42289515cdd43b60104b0b9785e8f169881064f7e443a1e` |
| master_priv | `9c2dfb8198496c7ef16e55ef6ec7926ae23563d94303f38da4df261b15b5b24c` |
| master_pub | `564c1894909735f6fe4972b99e484706fb9500b71d87aa4578221c62d1583cbc7939ff64719add8c534a30758e4ce80d6a15843e3509f1585dfd9d276ec28053` |
| commit | `6feb1121079d701596b8afb618948a1b8407ad4afddc6fb8720d9f78908abdb7` |
| master_tag | `b708a58bd18f2af25df2c7937633dd05` |
| Z | `b3c7edcafc740a8dd3dc95a57123da54488c71e72a078956d6af17fecd567df3` |
| K_adv | `65815eb48a2ac98edd76d662c0e600deb17580f957de878f069c83253f2e53a3` |
| K_status | `d5a9b0cf2975addbb8d3b2454a552c29d249ded3c068cdf8a8c9212347aa5019` |
| phone_tag | `c83acd3b997145372b6932e16bf7e38c` |
| Check number | `687052` |
| Pairing frame | `e707f56e-227f-3c9a-524b-1e6feb112107` |
| Identity frame, slot 2000000 | `e707f56e-217f-3c9a-524b-1e182003feb6` |
| Identity frame, slot 2000001 | `e707f56e-217f-3c9a-524b-1ea1f5e113a9` |
| Status: active, counter 1 | `0201000000010874c2d83a204309` |
| Status: replaced, counter 2 | `0203000000022692e21d53dde01a` |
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
| `engine` | Registration, code checks, presence and blacklist. No Bluetooth or UI code. |
| `store` | SQLite access and migrations |
| `commands` | Tauri commands and events |

A **sighting** contains the frame (its type, device ID and 5-byte code), RSSI in dBm, time, and a transport handle for connecting back. The engine checks the code. Cryptography belongs in `protocol`.

The engine must take the time from an injected clock, so tests can run without waiting.

The simulator must be available in development builds. It must be able to add phones, change their RSSI, make them go silent, copy a broadcast, send wrong and expired codes, and carry out a registration, so the whole app can be built and tested without a phone.

## 6. Scanning

- Scan continuously with an **empty** filter. The identity UUID differs per phone, so filter in code after receiving.
- Check every service UUID in an advertisement. Ignore any without the right prefix and version.
- Create a sighting only from a **fresh advertisement event with an RSSI value**. Never create one by polling the library's list of known devices, because operating systems cache old entries.
- Do not identify a phone by its Bluetooth address. Android changes it regularly, and macOS hides it.
- Confirm that `btleplug` reports repeated advertisements on each OS, not only the first. Presence depends on this.
- Ignore valid frames with an unknown device ID. Write a debug log line, and store nothing.
- Scanning runs in Rust and must continue when the window is closed.
- On Windows, scan passively. Scan requests only add traffic.
- The Bluetooth library's device list is emptied hourly, or at the setting `device_limit`: default 5000, allowed 50 to 5000, applied after a restart.

## 7. Registration

1. The operator adds a user by name, or selects an existing user and clicks **Re-register**.
2. The app generates a 6-byte device ID and the secret `S` with a secure random generator, checks that the ID has never been used, and stores the ID as `pending`. `S` and the unconfirmed keys are kept in memory only.
3. The app shows the QR code with a 2-minute countdown and a cancel button.
4. On a pairing frame for that ID, at any signal strength, it carries out section 4.5 and then shows the 6-digit check number with **Matches** and **Does not match**.
5. On **Matches**, one database transaction must:
   - save the keys and set the new device to `active`
   - set the user's previous live device, if any, to `blacklisted`
   - write the `registered` event, and a `blacklisted` event for the old device
6. The app sends a signed `active` to the phone, ahead of any other status, and shows a success message.

Rules:

- If the 2 minutes run out, the operator cancels or chooses **Does not match**, discard the secret and keys, and delete the pending row. The previous device keeps working.
- Delete leftover pending rows when the app starts.
- A new user whose registration fails stays in the list, marked "No phone".
- Allow only one registration at a time.
- Each user has at most one live phone.
- A reinstall or a new phone always needs a new registration. There is no way to reuse an ID.

## 8. Invalid broadcasts and blacklist

### Invalid broadcasts

- A frame with a wrong or expired code changes no presence, status or visit, and is never answered.
- Write an `invalid_seen` event as section 4.3 says, and list it in alerts.
- Show "Phone clock is wrong" in the live view when section 4.3 says so.
- There is no conflict state any more. Old `conflict` devices and events stay readable in history.

### Blacklist

- Blacklisting is permanent. An ID is never reissued.
- **Block now** blacklists a user's current ID immediately, for a lost phone. Ask for confirmation first.
- If the user was present, the visit ends at that moment.
- When a blacklisted ID is heard with a valid code, send `replaced`, highlight it in alerts, and never log it as present.
- Write a `blacklisted_seen` event on the first sighting, and again only after the ID has been silent for 10 minutes.

## 9. Presence

### Settings

| Key | Default | Allowed |
|---|---|---|
| `enter_rssi` | -70 dBm | -100 to -20 |
| `enter_seconds` | 5 | 1 to 60 |
| `leave_rssi` | -80 dBm | -100 to -20 |
| `leave_seconds` | 180 | 5 to 3600 |

`leave_rssi` must be lower than `enter_rssi`. Reject any other combination with a clear message, and save all four values together.

Changes must apply immediately, without restarting the app or the scan, and without ending current visits.

### Rules

Evaluate each active device on every sighting and once per second.

- **Smoothed RSSI** is the mean of the readings from the last 30 seconds. With no readings in that time, there is no value.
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

- The engine decides which status each device should have. The transport delivers it.
- Follow the delivery rules in section 4.6: only on a change, saved in the database, new registrations first.
- Steps: connect, discover services, write with response, disconnect.
- Make one connection at a time, with a 10-second timeout for the whole operation.
- On failure, retry after 5, 10 and 30 seconds, then as section 4.6 says, only while the phone is still being heard.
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
  instance_id     TEXT,                -- version 1 only, kept for old rows
  status          TEXT NOT NULL CHECK (status IN ('pending','active','conflict','blacklisted')),
  created_at      TEXT NOT NULL,
  blacklisted_at  TEXT,
  last_seen_at    TEXT,                -- update at most every 10 seconds
  key_adv          BLOB,               -- 32 bytes; NULL for version 1 devices
  key_status       BLOB,               -- 32 bytes; kept after blacklisting
  status_counter   INTEGER NOT NULL DEFAULT 0,
  last_slot        INTEGER,
  delivered_status TEXT
);

-- one live phone per user
CREATE UNIQUE INDEX one_live_device ON devices(user_id)
  WHERE status IN ('active','conflict');

CREATE TABLE events (
  id         TEXT PRIMARY KEY,         -- UUID
  device_id  TEXT REFERENCES devices(id),  -- NULL for scan events
  type       TEXT NOT NULL CHECK (type IN (
               'registered','enter','leave','conflict',
               'blacklisted','blacklisted_seen','invalid_seen',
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

**Migration to schema version 2:** back up the database file first. Keep all users, devices and events. Blacklist every live version 1 device, with a `blacklisted` event, in the same transaction. SQLite cannot change a `CHECK`, so rebuild `events` and keep its row order. If a stored `leave_seconds` is 60 or `device_limit` is 500 (the old defaults), change it to the new default.

Never write keys or secrets to the log, the UI or an error message.

Events are never changed or deleted. UUID keys and UTC times are deliberate, so a shared server can be added later without collisions.

## 12. User interface

### Live

- One row per user: name, state, smoothed dBm, and time last heard.
- States: Present, Away, Clock wrong, No phone.
- A wrong clock appears at the top and is highlighted with text and an icon, not colour alone.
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
- Load in pages, so a long history stays fast. Every visit must be reachable: a day can have thousands.
- History belongs to the user and continues across phones.

### Users

Add, rename, re-register and block now. Show each user's current and past IDs.

### Alerts

List invalid broadcasts, blacklisted phones that were heard and old conflicts, with times.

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

- prints the time, device ID, code and RSSI for each valid frame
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

The version 2 protocol changes were approved on 2026-12-30. The project owner dropped its crowd test and its 2-hour locked-phone test, for lack of devices. So it is **not known** whether one desktop hears 1000 phones in a room, or whether the code keeps changing through a long lock. Say so in the README. Do not claim either.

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
3. A registration completes only after a valid key exchange and **Matches**. A wrong secret, a changed tag, **Does not match** and a second phone with the same QR code all register nothing.
4. A registration that times out leaves the previous device active.
5. Re-registering activates the new ID and blacklists the old one in one transaction.
6. Wrong, expired and older codes change nothing except the alert in section 4.3. A copied frame stops working when its slot is no longer accepted.
7. With 1000 phones: a restart sends no statuses, a new registration is told next, and one tick with 1000 sightings takes under 1 second.
8. A blacklisted phone is never logged as present, and `blacklisted_seen` follows the 10-minute rule.
9. A phone hovering between -70 and -80 dBm does not flicker between present and away.
10. The `leave` time is the last in-range sighting.
11. Changing a setting takes effect without a restart. Invalid combinations are rejected.
12. Sleep and crash both produce an Interrupted visit with a sensible end time.
13. History continues for a user across two phones.
14. Changing `branding.json` and `productName` renames the app everywhere, and existing data still loads.
15. With a real phone: register, walk away, return, and see two visits.
16. With a real phone: a copied broadcast from another device is no longer accepted after 45 minutes.

## 16. Definition of done

- All automated tests pass, and items 15 and 16 have been confirmed by a person.
- The README covers setup, running with the simulator, building on each OS, and renaming the app.
- Known problems and any departures from this spec are listed in the README.
