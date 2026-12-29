# Mobile app specification (the "phone app")

| | |
|---|---|
| Working name | Beacon (may change, see section 2) |
| Platform | Android only |
| Counterpart | Desktop app ("the master"), working name Sentinel, specified in `desktop-spec.md` |
| Spec version | 1.0, 2026-12-29 |
| Stage | Prototype |

This file is self-contained. You do not need the desktop spec to build the phone app.

In this document, **must** is a requirement and **should** is a strong preference. If a requirement turns out to be impossible or wrong, stop and report it. Do not work around it silently.

## 1. What the system does

People register their Android phone with a desktop app, called the master. Each phone then broadcasts a unique ID over Bluetooth Low Energy (BLE). The master listens, decides when a registered phone comes near or leaves, and keeps the history.

The phone app has three jobs:

1. Scan the master's QR code to get an ID.
2. Broadcast that ID reliably, including with the screen locked.
3. Show the status that the master sends back.

The phone app makes no decisions about distance, presence, conflicts or history. The master owns all of that.

### Out of scope for version 1

Do not build these:

- iPhone support
- Accounts, a server or any internet feature
- Shared secrets, rotating codes or any authentication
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
  "instanceId": "a1b2c3d4",
  "deviceId": "7f3c9a524b1e",
  "status": "active",
  "broadcastEnabled": true,
  "registeredAt": "2026-12-29T17:48:00.000Z",
  "statusAt": "2026-12-29T17:48:04.000Z"
}
```

- `instanceId`: created with `SecureRandom` on first launch. It never changes for the life of the install, including when a new QR code is scanned.
- `deviceId`: null until a QR code is scanned.
- `status`: `unregistered`, `waiting`, `active`, `conflict` or `replaced`.

Nothing may survive a reinstall or move to another phone:

- Set `android:allowBackup="false"`.
- Add `dataExtractionRules` that exclude everything from both cloud backup and device transfer.
- Do not store either ID anywhere else, such as shared storage, Block Store or the account.

This is deliberate. A reinstall or a new phone must always be registered again with a new ID.

## 7. Registration

1. The user opens the QR scanner and scans the code on the master's screen.
2. The app validates the payload using section 4.4.
3. If this phone already has an ID, it asks for confirmation before replacing it.
4. It saves the new `deviceId`, sets `status` to `waiting`, and starts broadcasting immediately.
5. When the master writes `active`, the app shows that registration succeeded.

Rules:

- The master's QR code is valid for 2 minutes. If `waiting` lasts longer than that, show: "Not confirmed yet. Keep the phone near the laptop, or scan a new code." Keep broadcasting.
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
| Mode | `ADVERTISE_MODE_BALANCED` |
| Power | `ADVERTISE_TX_POWER_MEDIUM` |
| Connectable | true |
| Timeout | 0 (no limit) |
| Data | The identity frame as one service UUID, with name and power level excluded |

- Handle every `onStartFailure` code. Retry after 5, 15, 30 and then every 60 seconds, except when the feature is unsupported.
- When Bluetooth is turned off, stop cleanly and show it in the UI and notification. When it returns, reopen the GATT server and start advertising again.
- When the master disconnects, make sure advertising is still running. Restart it if needed, because a connection can end it on some phones.
- If `bluetoothLeAdvertiser` is null while Bluetooth is on, tell the user that this phone cannot broadcast.

### GATT server

- Open it before advertising starts, and wait for `onServiceAdded`.
- Accept writes as defined in section 4.5, and always send a response when one is requested.
- Reject reads, prepared writes and non-zero offsets with a suitable GATT error.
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
| `conflict` | Blocked: duplicate ID | Another phone is using this ID. Neither is being logged. Ask the operator to register this phone again. |
| `replaced` | No longer registered | This ID has been retired. Scan a new code to continue. |

Also show:

- Whether broadcasting is on, stopped or unavailable, with a Start or Stop button
- When the last status was received
- The device ID and instance ID in small text, for support
- Warnings for Bluetooth off, missing permissions and battery optimisation

Rules:

- `conflict` and `replaced` must be obvious, using an icon and text as well as colour. The notification must change too.
- A status can be out of date when the phone is away from the master. Show when it was received, and do not present it as live.
- The app must say plainly that it lets a laptop log when this phone is nearby. Broadcasting must never be hidden.

## 11. Order of work

### Milestone 0: feasibility test

Do this first. Build a minimal app containing the real `BroadcastService`, using the first test vector instead of a scanned code. It should log each status write with its time.

A person tests it on a Samsung Galaxy S24, using either the desktop feasibility scanner or a generic BLE tool on another device, such as nRF Connect.

| Check | Pass |
|---|---|
| Phone locked for at least 3 hours, within range | No gap of 60 seconds or more |
| Status written while the phone is locked | Received and logged |
| Advertised UUID | Exactly `e707f56e-117f-3c9a-524b-1ea1b2c3d400` |
| Broadcasting after a connection ends | Continues |

You cannot run this without hardware, because the Android emulator is not a substitute for a real Bluetooth radio. Provide the APK and instructions, and continue with milestones 1 and 2. **Do not report milestone 0 as passed until a person confirms it.** If it fails, stop and report before doing more Bluetooth work.

### Later milestones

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
3. Status parsing accepts the three valid values, ignores unknown ones, and rejects a wrong length.
4. The instance ID stays the same when a new QR code is scanned.
5. State survives the process being killed.
6. Every status shows the correct title and message.

On a real phone:

7. Broadcasting continues after the app is swiped away from recent apps, after a reboot, after an app update, and after Bluetooth is turned off and on.
8. After the user stops broadcasting, a reboot does not start it again.
9. A status written while the phone is locked appears in the notification.
10. After an uninstall and reinstall, the app is unregistered and has a new instance ID.
11. Two phones that scan the same QR code both show the conflict.
12. Changing `branding.xml` renames the app everywhere, and the new build installs over the old one with its state intact.

After a force stop in system settings, Android blocks the app until the user opens it again. This is expected.

## 13. Definition of done

- All automated tests pass, and items 7 to 12 have been confirmed by a person.
- The project produces an installable APK.
- The README covers setup, building, permissions, testing without the desktop app, and renaming the app.
- Known problems and any departures from this spec are listed in the README.
