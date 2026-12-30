# Mobile app specification (the "phone app")

| | |
|---|---|
| Working name | Beacon (may change, see section 2) |
| Platform | Android only |
| Counterpart | Desktop app ("the master"), working name Sentinel, specified in `desktop-spec.md` |
| Spec version | 2.0, 2026-12-30 |
| Stage | Prototype |

This file is self-contained. You do not need the desktop spec to build the phone app.

In this document, **must** is a requirement and **should** is a strong preference. If a requirement turns out to be impossible or wrong, stop and report it. Do not work around it silently.

## 1. What the system does

People register their Android phone with a desktop app, called the master. Each phone then broadcasts a unique ID over Bluetooth Low Energy (BLE). The master listens, decides when a registered phone comes near or leaves, and keeps the history.

The phone app has three jobs:

1. Scan the master's QR code to get an ID.
2. Broadcast that ID reliably, including with the screen locked.
3. Show the status that the master sends back.

The phone app makes no decisions about distance, presence or history. The master owns all of that.

### Out of scope for version 1

Do not build these:

- iPhone support
- Accounts, a server or any internet feature
- Any authentication beyond section 4
- History or distance on the phone
- Registering with more than one master
- Keeping an ID after a reinstall or on a new phone

## 2. Names must be replaceable

"Beacon" and "Sentinel" are working names. Renaming either app must need edits to one resource file only.

- Define both names once, in `res/values/branding.xml`:

```xml
<resources>
    <string name="app_name" translatable="false">Beacon</string>
    <string name="counterpart_name" translatable="false">Sentinel</string>
</resources>
```

- All other text must insert these as parameters, for example `Open %1$s on your laptop`. This includes the notification and permission explanations.
- These must use neutral identifiers and must **not** change on a rename, so updates still install over the old version:

| Item | Value |
|---|---|
| `applicationId` and namespace | `dev.proximity.phone` |
| Notification channel ID | `broadcast` |
| State file | `state.json` |

- Do not use either working name in class names, package names, log tags or the protocol.
- Add a test or CI check that searches the source for both working names and fails if they appear outside `branding.xml` and documentation. The English word "beacon" should therefore not be used in code. Use "broadcast" or "advertiser".

## 3. Technology

| Part | Choice |
|---|---|
| Language | Kotlin |
| UI | Jetpack Compose |
| Bluetooth | Android's own APIs, no third-party BLE library |
| QR scanning | CameraX with ML Kit barcode scanning, bundled model |
| Minimum version | Android 8.0 (API 26) |
| Target version | Latest stable API level |

Registration and broadcasting must work with no internet connection. The bundled ML Kit model is needed for this, because the other version downloads its model.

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

| Component | Responsibility |
|---|---|
| `protocol` | Encode frames, parse QR payloads and status values. Plain Kotlin, no Android imports. |
| `state` | Load and save the stored state, and expose it as a `StateFlow` |
| `BroadcastService` | Foreground service that owns the advertiser and the GATT server |
| `receivers` | Restart the service after a reboot or an app update |
| `ui` | Compose screens. They read state and send commands, and contain no Bluetooth code. |

The service must work with no activity alive.

## 6. Stored state

Store one JSON file, `state.json`, in `context.noBackupFilesDir`, written with `AtomicFile`:

```json
{
  "deviceId": "7f3c9a524b1e",
  "status": "active",
  "broadcastEnabled": true,
  "registeredAt": "2026-12-29T17:48:00.000Z",
  "statusAt": "2026-12-29T17:48:04.000Z",
  "statusCounter": 1,
  "pending": null
}
```

- `pending`: the device ID, scan time and last accepted counter of a registration whose check number has been shown but which is not yet confirmed, or null. An attempt that has not got that far is kept in memory only. The current ID stays in `deviceId` until then.
- `K_adv` and `K_status` are imported into Android Keystore as non-exportable HMAC keys, under aliases for current and pending. They are never in this file or in a log. Delete a set only when section 4.5 says it is discarded or replaced. `S` and the key pair are kept in memory only.
- `statusCounter`: the last accepted counter.
- A state file from version 1 becomes `replaced` with no broadcasting, and the app asks for a new code.
- `deviceId`: null until a QR code is scanned.
- `status`: `unregistered`, `waiting`, `active` or `replaced`.

Nothing may survive a reinstall or move to another phone:

- Set `android:allowBackup="false"`.
- Add `dataExtractionRules` that exclude everything from both cloud backup and device transfer.
- Do not store either ID anywhere else, such as shared storage, Block Store or the account.

This is deliberate. A reinstall or a new phone must always be registered again with a new ID.

## 7. Registration

1. The user opens the QR scanner and scans the code on the master's screen.
2. The app validates the payload using section 4.4.
3. If this phone already has an ID, it asks for confirmation before replacing it.
4. It shows `waiting` and starts broadcasting the pairing frame immediately.
5. After the key exchange in section 4.5 it saves the new ID as `pending` with its keys, then shows the 6-digit check number and asks the user to compare it with the laptop.
6. When the master writes a valid signed `active`, the pending ID and keys replace the old ones, and the app shows that registration succeeded.
7. If that has not happened 3 minutes after the scan, it follows section 4.5: it discards an attempt without keys, or keeps the new keys and chooses which ID to broadcast. With no old ID it keeps broadcasting the new one and shows "Not confirmed yet. Keep the phone near the laptop, or scan a new code." The status screen offers **Cancel** while a registration is waiting. Once a check number has been shown, Cancel first warns: "If the laptop already says registered, this phone will have to be registered again."

Rules:

- The master's QR code is valid for 2 minutes. If `waiting` lasts longer than that, show: "Not confirmed yet. Keep the phone near the laptop, or scan a new code." Then follow step 7.
- If the old ID is `replaced` while new keys are held, keep showing `waiting` for 3 minutes. If no `active` has come by then, show `replaced` and ask for a new code, but keep the new keys.
- An invalid code shows a short message and scanning continues.
- A new code can be scanned in any status.

## 8. Broadcasting

### Foreground service

- Type `connectedDevice`, with an ongoing notification that shows the current status and opens the app.
- Start it from the UI when the user registers or taps Start.
- Return `START_STICKY`, and restore everything from `state.json` when restarted with a null intent.
- Restart after `BOOT_COMPLETED` and `MY_PACKAGE_REPLACED`, if a device ID exists and `broadcastEnabled` is true.

### Advertiser

| Setting | Value |
|---|---|
| Interval | 1 second (`AdvertisingSetParameters.INTERVAL_HIGH`) |
| Power | `ADVERTISE_TX_POWER_MEDIUM` |
| Connectable | true |
| Timeout | 0 (no limit) |
| Data | The current frame as one service UUID, with name and power level excluded |

- Change the code at every slot boundary (section 4.3), also while the phone is locked and idle. Replace the data without stopping the advertisement. Use an alarm that is allowed while idle, and recompute at once after a reboot, a clock change, or the service restarting. Log each change, so that a missed slot can be seen.
- Handle every `onStartFailure` code. Retry after 5, 15, 30 and then every 60 seconds, except when the feature is unsupported.
- When Bluetooth is turned off, stop cleanly and show it in the UI and notification. When it returns, reopen the GATT server and start advertising again.
- When the master disconnects, make sure advertising is still running. Restart it if needed, because a connection can end it on some phones.
- If `bluetoothLeAdvertiser` is null while Bluetooth is on, tell the user that this phone cannot broadcast.

### GATT server

- Open it before advertising starts, and wait for `onServiceAdded`.
- Accept writes as defined in sections 4.5 and 4.6, and always send a response when one is requested.
- On the pairing characteristic, support reads at an offset and prepared writes, only while a registration is pending. Keep each connection's progress separate. Everywhere else, reject reads, prepared writes and non-zero offsets with a suitable GATT error.
- Save an accepted status to `state.json` before updating the UI.
- Ignore status writes while no device ID is stored.

### Start and stop

- The user can stop and start broadcasting at any time. Stopping ends the service and removes the notification, and is remembered after a reboot.
- Never start broadcasting again without the user's action after they have stopped it.

## 9. Permissions

| Permission | When | Why |
|---|---|---|
| `BLUETOOTH`, `BLUETOOTH_ADMIN` | Up to API 30 (`maxSdkVersion="30"`) | Broadcasting on older versions |
| `BLUETOOTH_ADVERTISE` | API 31+, runtime | Broadcasting |
| `BLUETOOTH_CONNECT` | API 31+, runtime | GATT server and Bluetooth state |
| `CAMERA` | Runtime, when opening the scanner | QR code |
| `POST_NOTIFICATIONS` | API 33+, runtime | Service notification |
| `FOREGROUND_SERVICE` | Install | Service |
| `FOREGROUND_SERVICE_CONNECTED_DEVICE` | API 34+, install | Service type |
| `RECEIVE_BOOT_COMPLETED` | Install | Restart after a reboot |
| `REQUEST_IGNORE_BATTERY_OPTIMIZATIONS` | Install | Exemption prompt |
| `WAKE_LOCK` | Install | Keep start and retry timers running while the phone is locked |

- Do not request location or `BLUETOOTH_SCAN`. This app never scans.
- Declare `android.hardware.bluetooth_le` as a required feature.
- Explain each permission in one sentence before asking. If one is denied permanently, link to the system settings.
- If notifications are denied, broadcasting must still work.

### Battery optimisation

Reliable broadcasting depends on this, especially on Samsung phones.

- After registration, ask the user to exempt the app from battery optimisation.
- On Samsung phones, also explain how to add it to the list of apps that never sleep.
- Show a warning on the status screen while the app is not exempt.

## 10. User interface

There are two screens. Keep them simple.

### Scan screen

- Camera preview with a one-line instruction that names the desktop app.
- Shown on first launch, and from "Scan new code" on the status screen.

### Status screen

| Status | Title | Message |
|---|---|---|
| `unregistered` | Not registered | Scan the code shown on your laptop. |
| `waiting` | Waiting for confirmation | Keep the phone near the laptop. |
| `active` | Registered | This phone is broadcasting its ID to nearby devices. |
| `replaced` | No longer registered | This ID has been retired. Scan a new code to continue. |

Also show:

- Whether broadcasting is on, stopped or unavailable, with a Start or Stop button
- When the last status was received
- The device ID in small text, for support
- The check number, large, while a registration waits for the operator
- Warnings for Bluetooth off, missing permissions and battery optimisation

Rules:

- `replaced` must be obvious, using an icon and text as well as colour. The notification must change too.
- A status can be out of date when the phone is away from the master. Show when it was received, and do not present it as live.
- The app must say plainly that it lets a laptop log when this phone is nearby. Broadcasting must never be hidden.

## 11. Order of work

### Milestone 0: feasibility test

Do this first. Build a minimal app containing the real `BroadcastService`, using the ID and keys in section 4.8 instead of a scanned code. It should log each status write with its time.

A person tests it on a Samsung Galaxy S24, using either the desktop feasibility scanner or a generic BLE tool on another device, such as nRF Connect.

| Check | Pass |
|---|---|
| Phone locked for at least 3 hours, within range | No gap of 60 seconds or more |
| Status written while the phone is locked | Received and logged |
| Advertised UUID | Exactly the identity frame for the current slot, with the keys in section 4.8 |
| Broadcasting after a connection ends | Continues |

You cannot run this without hardware, because the Android emulator is not a substitute for a real Bluetooth radio. Provide the APK and instructions, and continue with milestones 1 and 2. **Do not report milestone 0 as passed until a person confirms it.** If it fails, stop and report before doing more Bluetooth work.

### Later milestones

The version 2 protocol changes were approved on 2026-12-30. The project owner dropped its crowd test and its 2-hour locked-phone test, for lack of devices. So it is **not known** whether one desktop hears 1000 phones in a room, or whether the code keeps changing through a long lock. Say so in the README. Do not claim either.

1. `protocol` and `state`, with unit tests
2. Scan and status screens, with previews for every status
3. Full registration flow with the service
4. Restart after reboot, app update and Bluetooth off/on
5. Permissions and battery optimisation
6. End-to-end test with the real desktop app

## 12. Acceptance tests

Automate 1 to 6.

1. All three frame test vectors pass.
2. QR parsing accepts the example and extra fields. It rejects a wrong version, uppercase hex, a wrong length, and text that is not JSON.
3. Status parsing accepts the two valid values with a correct tag and a higher counter, ignores everything else, and rejects a wrong length.
4. The old ID and keys survive a scan that is never confirmed, and are replaced only by a valid `active`.
5. State survives the process being killed.
6. Every status shows the correct title and message.

On a real phone:

7. Broadcasting continues after the app is swiped away from recent apps, after a reboot, after an app update, and after Bluetooth is turned off and on.
8. After the user stops broadcasting, a reboot does not start it again.
9. A status written while the phone is locked appears in the notification.
10. After an uninstall and reinstall, the app is unregistered and its keys are gone.
11. When two phones scan the same QR code, at most one is registered.
12. Changing `branding.xml` renames the app everywhere, and the new build installs over the old one with its state intact.

After a force stop in system settings, Android blocks the app until the user opens it again. This is expected.

## 13. Definition of done

- All automated tests pass, and items 7 to 12 have been confirmed by a person.
- The project produces an installable APK.
- The README covers setup, building, permissions, testing without the desktop app, and renaming the app.
- Known problems and any departures from this spec are listed in the README.
