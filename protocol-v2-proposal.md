# Protocol version 2: proposal

Status: **approved by the project owner on 2026-12-30** and copied into both specs, which now take precedence over this file. The owner dropped the hardware tests in section 10 for lack of devices. Kept as background.

## 1. Goals

1. A device that was not registered cannot be logged as present by making up, or altering, a broadcast.
2. One desktop copes with 1000 registered phones in the same room.

### What it does not stop

- **Replay:** a copied broadcast works until its code expires: up to 30 minutes, or 45 if the phone's clock runs ahead.
- **Relay:** someone who forwards a real phone's broadcasts live to another place is not detected.
- **Lending:** a user can hand their phone to somebody else.
- **The laptop:** anyone who can read the desktop's database file can read the keys.
- **Tracking:** the device ID is still sent openly.
- **Jamming:** radio interference can still make phones seem away.

It must still not be described as proof of attendance.

## 2. What changes

| | Version 1 | Version 2 |
|---|---|---|
| Identity | Device ID and instance ID, both copyable | Device ID and a code that changes every 15 minutes |
| QR code | Device ID | Device ID and a one-time secret |
| Registration | First phone heard wins | Key exchange, then the operator compares a 6-digit number |
| Status write | Unsigned | Signed and numbered |
| Same QR scanned twice | Conflict | The second phone is never registered |
| Status after a desktop restart | Sent again to every phone | Sent only when it changes |
| Advertising interval | 250 ms | 1 s |

Every phone must be registered again. The desktop ignores version 1 frames.

## 3. Constants and notation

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

## 4. Frames

Both frames are 16 bytes, sent as one 128-bit service UUID, with version 1's byte order and advertisement rules.

| Bytes | Identity frame | Pairing frame |
|---|---|---|
| 0-3 | Prefix | Prefix |
| 4 | `21` | `22` |
| 5-10 | Device ID | Device ID |
| 11-15 | `HMAC(K_adv, "proximity/2 adv" \| ID \| slot)[5]` | `C[5]`, see section 6 |

`slot` is the UTC Unix time in seconds divided by 900, rounded down, as 4 bytes.

### Desktop rules for an identity frame

1. Unknown device ID: ignore, store nothing.
2. Accept the code for the current slot, the one before or the one after.
3. Reject a slot older than the newest already accepted for that device. Save that slot in the database.
4. A frame with a wrong code never changes presence, status or history. It creates no conflict and no delivery record.
5. If a wrong code matches a slot within 24 hours either way, show "Phone clock is wrong" for that user. Check this at most once a minute per device.
6. If other wrong codes for one ID continue for a minute, write one alert, "Invalid broadcasts using this ID", at most every 10 minutes.
7. Cache the three valid codes per device, so that a sighting normally costs a comparison and not an HMAC.

## 5. QR code

```json
{ "v": 2, "id": "7f3c9a524b1e", "s": "000102030405060708090a0b0c0d0e0f" }
```

`s` is `S`, 16 bytes from a secure random generator, as 32 lowercase hex characters. It is used once and never logged. The other rules of version 1 stay.

## 6. Registration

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
- The phone **keeps its old ID and keys** until it receives a valid signed `active` for the new one. If that has not come after 3 minutes, it goes back to broadcasting the old ID.
- The phone starts sending identity frames for the new ID at step 7. The desktop does not log them before step 9.
- `C` comes first so that an attacker in the middle cannot search for keys that give the same check number. Do not change the order.

## 7. Status write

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
- The keys of a blacklisted device are kept, so that `replaced` can still be signed.

### Delivery

- Save each device's last delivered status in the database. Send only when the wanted one differs. A restart sends nothing.
- Order: a new registration first, then `replaced`, then everything else.
- After three failures in a row, try that phone at most every 10 minutes.
- Send only in answer to a frame with a valid code. This also bounds the delivery records to registered devices.

## 8. Storage

**Desktop**, database version 2, new columns on `devices`: `key_adv`, `key_status`, `status_counter`, `last_slot`, `delivered_status`. Existing users and history are kept. Existing live devices are blacklisted by the migration. The `conflict` status and event stay readable for old history only.

**Phone:** import both keys into Android Keystore as HMAC keys, never into `state.json` or a log. The device ID, status and last counter stay in `state.json`. `instanceId` is no longer sent.

## 9. Settings for 1000 phones in the room

| Setting | Now | Proposed |
|---|---|---|
| Advertising interval | 250 ms | 1 s |
| Smoothing window | 7 s | 30 s |
| Leave time | 60 s | 180 s |
| Nearby devices kept in memory | 500 | 5000 (about 110 MB) |
| Windows scanning | Active | Passive, as scan requests only add traffic |

Estimates for 1000 phones, from a model of random collisions and the real presence code. They are **not radio measurements**. "Reception" is the share of packets the laptop catches with no other phones around. The S24 test suggests about 18%.

| Reception | Settings | Present, median / 90% within | False departures per phone per hour |
|---|---|---|---|
| 18% | Now | 123 s / 365 s | 3.7 |
| 18% | Proposed | 26 s / 48 s | 0.00 |
| 10% | Now | 356 s / 1298 s | 4.1 |
| 10% | Proposed | 47 s / 126 s | 0.00 |

The costs: a departure is noticed after 3 minutes instead of 1, although it is still recorded at the last in-range time, and signal readings react more slowly.

History also needs real paging, because it stops at 450 rows today.

## 10. Checks before and during the build

1. **Crowd test, first.** It decides whether one laptop is enough. Twenty BLE development boards each advertising every 20 ms make the same 1000 packets a second as 1000 phones at 1 s. Put them around the room, with one real phone at 1 s, and record that phone's gaps for 30 minutes. Pass: no gap of 60 s or more and at least 0.05 readings a second. If it fails, one receiver is not enough, and several receivers would be a new decision.
2. **Locked phone.** The code must change every 15 minutes while the phone is idle. Android limits idle alarms to about one every 9 to 15 minutes, and exact ones need either a permission or the battery exemption. Leave a phone locked for 2 hours and check that every slot changes on time. This also covers the long locked test that was dropped.
3. **Replacing the advertised UUID** without stopping, using `AdvertisingSet.setAdvertisingData`, on the S24 and one other phone.
4. **Long reads and writes** between the Mac, Windows and Android.

## 11. Test vectors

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
