# A Rotating-Code Protocol for Proximity Logging over Bluetooth Low Energy

*Protocol specification, version 2*

Proximity Logger project · prototype

30 December 2026

## Abstract

This paper describes how a phone and a computer identify each other in a small proximity logging system. A phone announces itself in ordinary Bluetooth Low Energy advertisements, without pairing. Registration binds the phone to the computer through a one-time secret shown as a QR code, an elliptic-curve key exchange and a six-digit number compared by a person. Each announcement then carries a code that changes every fifteen minutes, and each status the computer returns is signed. The paper gives the wire formats byte by byte, the rules on each side, test vectors, and an account of what the protocol does not protect against.

**Keywords:** Bluetooth Low Energy; advertising; ECDH; HKDF; HMAC; rotating identifiers; proximity

## Contents

- [1 Introduction](#1-introduction)
- [2 Overview](#2-overview)
  - [2.1 Roles](#21-roles)
  - [2.2 Constants and notation](#22-constants-and-notation)
  - [2.3 Cryptographic building blocks](#23-cryptographic-building-blocks)
- [3 The advertisement](#3-the-advertisement)
  - [3.1 Why advertising](#31-why-advertising)
  - [3.2 Timing and power](#32-timing-and-power)
- [4 Frames](#4-frames)
  - [4.1 From bytes to UUID](#41-from-bytes-to-uuid)
  - [4.2 Rotating codes](#42-rotating-codes)
  - [4.3 How the master judges a frame](#43-how-the-master-judges-a-frame)
- [5 The QR code](#5-the-qr-code)
- [6 Registration and key establishment](#6-registration-and-key-establishment)
  - [6.1 Messages](#61-messages)
  - [6.2 Key derivation](#62-key-derivation)
  - [6.3 The check number](#63-the-check-number)
  - [6.4 Rules of state](#64-rules-of-state)
- [7 The status channel](#7-the-status-channel)
  - [7.1 GATT layout](#71-gatt-layout)
  - [7.2 The status value](#72-the-status-value)
  - [7.3 Delivery](#73-delivery)
- [8 Implementation methods](#8-implementation-methods)
  - [8.1 On the phone (Android, Kotlin)](#81-on-the-phone-android-kotlin)
  - [8.2 On the master (Rust)](#82-on-the-master-rust)
- [9 Life of a device ID](#9-life-of-a-device-id)
- [10 Security analysis](#10-security-analysis)
- [11 Test vectors](#11-test-vectors)
- [12 Changing the protocol](#12-changing-the-protocol)
- [References](#references)

## 1 Introduction

The system records when registered Android phones come near one computer, the **master**, and when they leave. The protocol therefore has to let one scanner hear many phones without connecting to them, make a copied announcement stop working, and let the computer tell a phone whether it is still registered. It does not need the internet, a server or Bluetooth pairing.

## 2 Overview

### 2.1 Roles

**Table 1.** The two parties and their Bluetooth roles.

|  | Phone | Master (desktop) |
| --- | --- | --- |
| Bluetooth role | Peripheral: advertiser and GATT server | Central: scanner and GATT client |
| Sends | Its identity, all the time | A status, only when it changes |
| Connects | Never starts a connection | Briefly, to register or to write a status |
| Holds | One device ID and its keys (two during re-registration) | All IDs, keys and history |

![Figure](images/protocol/01.png)

**Figure 1.** The exchanges between phone, master and operator. Steps 1 to 5 happen once; 6 and 7 continue.

### 2.2 Constants and notation

**Table 2.** Protocol constants.

| Name | Value |
| --- | --- |
| `FRAME_PREFIX` | `e707f56e` |
| Frame type: identity, pairing | `21`, `22` |
| `STATUS_SERVICE_UUID` | `bd849a75-c99f-4a29-93ce-c2c4a7da3490` |
| `STATUS_CHARACTERISTIC_UUID` | `08c26f35-1c06-446c-b461-0c3fe8ad2e3c` |
| `PAIR_CHARACTERISTIC_UUID` | `5a0c4c1e-7d0b-4c55-9d0e-3f1b6a2f8e47` |

`HMAC` means HMAC-SHA256. `[n]` takes the first n bytes and `\|` joins byte strings. Quoted text is ASCII with no terminator. Integers are big-endian. `ID` is the 6 raw bytes of the device ID. A public key is a P-256 point written as X then Y, 64 bytes, without the `04` prefix.

### 2.3 Cryptographic building blocks

**Table 3.** Primitives and their purpose. All are standard and available in both platforms.

| Primitive | Used for | Reference |
| --- | --- | --- |
| ECDH on curve P-256 | A shared secret that is never transmitted | [1, 2] |
| HKDF-SHA256 | Turning that secret, `S` and the transcript into two keys | [3] |
| HMAC-SHA256 | Rotating codes, status tags, proof of possession | [4] |
| SHA-256 | The commitment to the phone’s public key | [5] |

Each side must reject a public key that is not a point on the curve, and must compare tags and codes in constant time, so that the time taken reveals nothing about a partly correct value.

## 3 The advertisement

### 3.1 Why advertising

A Bluetooth Low Energy device can announce itself in short packets on three advertising channels (37, 38 and 39) that any listener in range receives without connecting [6]. A master can therefore watch many phones at once. The phone uses **legacy advertising**, which every Bluetooth Low Energy computer can receive. Its data field holds 31 bytes, so the whole identity is packed into one 128-bit service UUID.

![Figure](images/protocol/02.png)

**Figure 2.** A legacy advertising packet (above) and its data field (below). The Bluetooth stack builds everything except the frame. The layout follows the Bluetooth specification; it was not captured from the air.

The advertisement carries no device name, manufacturer data, service data or transmit power, and not the status service UUID: there is no room for them.

### 3.2 Timing and power

**Table 4.** Advertising settings on the phone.

| Setting | Value |
| --- | --- |
| Mode | Legacy, connectable (and therefore scannable) |
| Interval | 1 second |
| Transmit power | Medium |
| Time limit | None: the phone advertises in every status |

A scanner does not receive every packet. The master is therefore built to tolerate gaps: its presence rules average over 30 seconds and declare a departure only after 180 seconds of silence or weak signal (by default).

## 4 Frames

A **frame** is the 16 bytes placed in the advertisement. There are two kinds, told apart by byte 4. Figures 3 and 4 show them with the values of the test vectors in Section 11.

![Figure](images/protocol/03.png)

**Figure 3.** The identity frame, sent by a registered phone.

![Figure](images/protocol/04.png)

**Figure 4.** The pairing frame, sent only while a registration is in progress.

**Table 5.** The fields of a frame.

| Bytes | Field | Purpose |
| --- | --- | --- |
| 0 to 3 | Prefix | Picks this system’s frames out of all other advertisements, without connecting |
| 4 | Type | `21` identity, `22` pairing |
| 5 to 10 | Device ID | 6 random bytes made by the master and carried in the QR code |
| 11 to 15 | Code or commitment | Proves possession of the key now, or ties the frame to one exchange |

### 4.1 From bytes to UUID

Byte 0 is the first pair of hexadecimal digits in the usual text form of the UUID, which groups the bytes 4, 2, 2, 2 and 6; fields therefore do not line up with the hyphens. The identity frame above reads `e707f56e-217f-3c9a-524b-1e182003feb6`. On air the sixteen bytes are sent in reverse order; the operating systems reverse them in both directions, so neither application does. The result is not a random UUID in the sense of RFC 9562 [7], so its version and variant bits are never checked.

### 4.2 Rotating codes

Time is divided into slots of 900 seconds. The slot number is the UTC Unix time divided by 900, rounded down, written as 4 bytes. The code in an identity frame is:

```text
code = HMAC(K_adv, "proximity/2 adv" | ID | slot)[5]
```

The master accepts the code of its current slot and of the slot on either side, which tolerates a phone clock that is some minutes out. It also remembers the newest slot it has accepted for each device, in the database, and rejects older ones.

![Figure](images/protocol/05.png)

**Figure 5.** Time slots and the window of accepted codes.

The phone changes its code at every slot boundary, also while locked, using an Android alarm that is allowed during idle periods, and recomputes it after a restart or a change of clock. It replaces the data of the running advertisement and does not stop it.

### 4.3 How the master judges a frame

![Figure](images/protocol/06.png)

**Figure 6.** The master’s decision for an identity frame.

A wrong code never changes presence, status or history. It can only lead to one of two messages:

- **Phone clock is wrong**, if the code matches a slot within 24 hours either way, newer than the newest accepted, and no valid code was heard in the last minute. This search runs at most once a minute per device.
- **Invalid broadcasts using this ID**, if other wrong codes continue for a minute; at most one such alert every 10 minutes.

The three valid codes of each device are cached, so that a normal sighting costs a comparison and not an HMAC computation.

## 5 The QR code

The QR code is the only channel from the master to the phone that does not use the radio. It holds UTF-8 JSON [8]:

```text
{"v":2,"id":"7f3c9a524b1e","s":"000102030405060708090a0b0c0d0e0f"}
```

**Table 6.** Fields of the QR code.

| Field | Content | Rule |
| --- | --- | --- |
| `v` | Protocol version | The number 2; a string or any other value is rejected |
| `id` | Device ID | Exactly 12 lowercase hexadecimal characters |
| `s` | Secret `S`, 16 bytes | Exactly 32 lowercase hexadecimal characters; used once, never logged |

The phone ignores unknown fields. Because `S` is secret, anyone who photographs the code during its two minutes of validity can attempt to register in the user’s place; the check number exposes this to the operator.

## 6 Registration and key establishment

Registration gives phone and master two shared keys that were never sent over the air. Both sides make a new P-256 key pair for each attempt; the phone also draws 16 random bytes `r` and commits to its public key with `C = SHA256(PhonePub \| r)` before it sees the master’s key.

![Figure](images/protocol/07.png)

**Figure 7.** Registration, from a new user to a registered phone.

### 6.1 Messages

**Table 7.** What is read and written on the pairing characteristic.

| Step | Action | Bytes | Content |
| --- | --- | --- | --- |
| 2 | Master reads | 32 | `C`; its first 5 bytes must match the pairing frame |
| 3 | Master writes | 80 | `MasterPub \| HMAC(S, "proximity/2 master" \| ID \| C \| MasterPub)[16]` |
| 5 | Master reads | 96 | `PhonePub \| r \| HMAC(K_status, "proximity/2 phone" \| T)[16]` |

In step 4 the phone checks the master tag; if it is wrong, it reveals nothing and starts again with new keys. In step 6 the master checks `C` and then the phone tag; if either is wrong, it drops that phone and keeps listening. These values are longer than one default Bluetooth packet, so the phone supports reads at an offset and prepared (long) writes on this characteristic only.

### 6.2 Key derivation

![Figure](images/protocol/08.png)

**Figure 8.** How the two keys are derived, and what each is used for.

```text
Z      = X coordinate of the ECDH result, 32 bytes
T      = ID | C | MasterPub | PhonePub | r
keys   = HKDF-SHA256(salt = S, input = Z,
                     info = "proximity/2 keys" | T, length = 64)
K_adv  = keys[0..32]     K_status = keys[32..64]
check  = first 8 bytes of HMAC(K_status, "proximity/2 check" | T),
         as a number, modulo 1000000, shown as 6 digits
```

### 6.3 The check number

The operator compares the number on the laptop with the number on the phone and chooses **Matches** or **Does not match**. Nothing is registered before that choice. The order of the messages matters: because the phone commits to its key in `C` first, an attacker placed between the two cannot search for keys that happen to give the same number on both sides. A blind guess succeeds about once in a million attempts, and each attempt needs a new QR code.

### 6.4 Rules of state

- **Matches** performs one database transaction: the new device becomes active, the user’s previous device is blacklisted, and both events are written.
- **Does not match**, cancelling, or 2 minutes passing on the master discards the ID, `S` and all keys.
- The phone keeps its old ID and keys until it receives a valid signed `active` for the new one.
- Before the check number is shown, the phone discards an attempt that is 3 minutes old. After it, the new keys are saved and no timer discards them; only a later scan that reaches the same point, or the user, does.
- While the phone holds two IDs, it broadcasts the new one if the scan is less than 3 minutes old, if there is no old ID, or if the old ID has been `replaced`; otherwise the old one.
- The phone answers step 3 once per attempt, across all connections.

## 7 The status channel

### 7.1 GATT layout

**Table 8.** The phone’s only GATT service.

| Characteristic | Properties | Value |
| --- | --- | --- |
| Status `08c26f35-…` | Write with response | 14 bytes |
| Pairing `5a0c4c1e-…` | Read, write; long values | 32, 80 and 96 bytes; only while registering |

### 7.2 The status value

![Figure](images/protocol/09.png)

**Figure 9.** The 14 bytes the master writes, shown for "active" with counter 1.

```text
tag = HMAC(K_status, "proximity/2 status" | ID | bytes 0-5)[8]
```

**Table 9.** Status values.

| Byte 1 | Meaning | What the phone shows |
| --- | --- | --- |
| `01` | Active: registered and working | Registered |
| `03` | Replaced: this ID is blacklisted | No longer registered |

The master saves the increased counter **before** each send, including retries, so a number is never used twice. The phone accepts only a correct tag with a counter higher than the last accepted, which stops a recorded status from being replayed.

**Table 10.** How the phone answers a write.

| The phone receives | Answer | Effect |
| --- | --- | --- |
| Correct tag, higher counter | Success | Saved, then shown |
| Wrong tag or old counter | Success | Ignored, so that an attacker learns nothing |
| Wrong length | Error `0x0D` | Rejected |
| Offset other than 0, or a long write | Error `0x07` or `0x06` | Rejected |
| A status it cannot check or save | Error `0x0E` | The master tries again |

### 7.3 Delivery

![Figure](images/protocol/10.png)

**Figure 10.** Delivery of a status by the master.

- A status is sent only when it differs from the last delivered one, which is stored; a restart of the master sends nothing.
- Order: a new registration first, then `replaced`, then everything else.
- For 10 minutes after **Matches**, the new `active` and the old `replaced` are retried every 30 seconds.
- One connection is open at a time: at most 8 seconds of work and 2 to disconnect. A failure never affects logging.

## 8 Implementation methods

### 8.1 On the phone (Android, Kotlin)

**Table 11.** Android interfaces used.

| Task | Method |
| --- | --- |
| Advertise | `BluetoothLeAdvertiser.startAdvertisingSet`, legacy mode [9] |
| Change the code | `AdvertisingSet.setAdvertisingData`, woken by `AlarmManager` |
| Stay alive | A foreground service of type `connectedDevice`; restarted after reboot and app update |
| Serve registration and status | `BluetoothManager.openGattServer`, one primary service |
| Keep keys | Android Keystore, as non-exportable HMAC keys [10]; `S` and the key pair only in memory |

After a connection ends, the phone starts a replacement advertisement and stops the old one once the new one is on air, because a connection ends advertising on some phones. A failed start is retried after 5, 15, 30 and then every 60 seconds.

### 8.2 On the master (Rust)

**Table 12.** Scanning on each operating system.

|  | macOS (and Linux) | Windows |
| --- | --- | --- |
| Method | `btleplug` scan with an empty filter [11] | `BluetoothLEAdvertisementWatcher`, passive scanning [12] |
| Why | One library for both | The library reports a phone’s UUID there only once |
| Sighting | One per advertisement event with a signal strength | One per received event |

No operating system filter is possible, since every phone and every slot gives a different UUID, so the master checks the prefix itself. It never polls the library’s list of known devices, which would keep a silent phone "seen". Repeats of one frame within 100 ms count once, a sighting more than 10 seconds old is ignored, and the protocol code is a module with no input, output or screen code. Windows and Linux builds have not been tried.

## 9 Life of a device ID

![Figure](images/protocol/11.png)

**Figure 11.** The states a device ID passes through on the master.

An ID is never issued twice. The keys of a blacklisted device are kept, so that `replaced` can still be signed for it.

## 10 Security analysis

The protocol raises the cost of casual imitation. It is **not** strong enough for access control, unlocking or proof of attendance, and must not be used for them.

**Table 13.** What the protocol checks, and what it cannot.

| Established | Not established |
| --- | --- |
| A frame’s code was made with the registered key, for about the present time | That the phone itself transmitted it, here |
| The phone registered is the one whose number the operator compared | Who is holding the phone |
| A status came from the master that registered the phone | That the phone received it promptly |

**Table 14.** Threats and outcomes.

| Attack | Outcome | Protected? |
| --- | --- | --- |
| Copy a broadcast and repeat it later | Works until the code expires: 30 minutes, or 45 if the phone clock is ahead | Partly |
| Relay a live broadcast to another place | The absent user appears present | No |
| Lend the phone to someone else | The history records the phone, not the person | No |
| Forge a frame for a known ID | Rejected; an alert after a minute | Yes |
| Forge or replay a status | Acknowledged and ignored | Yes |
| Stand between phone and master at registration | The two check numbers differ | Yes, if compared |
| Follow a phone by its broadcasts | The device ID is sent openly and does not change | No |
| Jam the radio | Phones appear to be away | No |
| Read the master’s database | Keys and history are readable; the file is not encrypted | No |

Protecting the computer’s user account and enabling disk encryption are therefore part of using the system sensibly.

## 11 Test vectors

Both applications test every value below, and test that each tag and code is rejected with one bit changed. The key exchange code behind them was checked against a NIST P-256 vector and an RFC 5869 vector. The private keys are for tests only.

**Table 15.** Inputs.

| Name | Value |
| --- | --- |
| ID | `7f3c9a524b1e` |
| S | `000102030405060708090a0b0c0d0e0f` |
| r | `101112131415161718191a1b1c1d1e1f` |
| phone\_priv | `06c805fb5175e8f9625a037b6667056f01713403c17c4a48147ab6d0bb3d52a8` |
| phone\_pub | `9685ee9bc7268d0bac1ce3551bbaf1bdac035cb1539a4add368051fec595d5040bd67bd1085b843ab42289515cdd43b60104b0b9785e8f169881064f7e443a1e` |
| master\_priv | `9c2dfb8198496c7ef16e55ef6ec7926ae23563d94303f38da4df261b15b5b24c` |
| master\_pub | `564c1894909735f6fe4972b99e484706fb9500b71d87aa4578221c62d1583cbc7939ff64719add8c534a30758e4ce80d6a15843e3509f1585dfd9d276ec28053` |

**Table 16.** Derived values and messages.

| Name | Value |
| --- | --- |
| commit (C) | `6feb1121079d701596b8afb618948a1b8407ad4afddc6fb8720d9f78908abdb7` |
| master\_tag | `b708a58bd18f2af25df2c7937633dd05` |
| Z | `b3c7edcafc740a8dd3dc95a57123da54488c71e72a078956d6af17fecd567df3` |
| K\_adv | `65815eb48a2ac98edd76d662c0e600deb17580f957de878f069c83253f2e53a3` |
| K\_status | `d5a9b0cf2975addbb8d3b2454a552c29d249ded3c068cdf8a8c9212347aa5019` |
| phone\_tag | `c83acd3b997145372b6932e16bf7e38c` |
| Check number | `687052` |
| Pairing frame | `e707f56e-227f-3c9a-524b-1e6feb112107` |
| Identity, slot 2000000 | `e707f56e-217f-3c9a-524b-1e182003feb6` |
| Identity, slot 2000001 | `e707f56e-217f-3c9a-524b-1ea1f5e113a9` |
| Active, counter 1 | `0201000000010874c2d83a204309` |
| Replaced, counter 2 | `0203000000022692e21d53dde01a` |

## 12 Changing the protocol

A change to any UUID, byte position, status value, QR field or advertisement rule makes a new protocol version, which both applications must adopt together. Each keeps the protocol in a module of its own and tests it against the vectors of Section 11.

## References

[1] NIST SP 800-56A Rev. 3, *Recommendation for Pair-Wise Key-Establishment Schemes Using Discrete Logarithm Cryptography*, 2018.

[2] NIST SP 800-186, *Recommendations for Discrete Logarithm-Based Cryptography: Elliptic Curve Domain Parameters*, 2023.

[3] H. Krawczyk and P. Eronen, RFC 5869, *HMAC-based Extract-and-Expand Key Derivation Function*, 2010.

[4] H. Krawczyk, M. Bellare and R. Canetti, RFC 2104, *HMAC: Keyed-Hashing for Message Authentication*, 1997.

[5] NIST FIPS 180-4, *Secure Hash Standard*, 2015.

[6] Bluetooth SIG, *Bluetooth Core Specification*, version 5.4, 2023.

[7] K. Davis, B. Peabody and P. Leach, RFC 9562, *Universally Unique IDentifiers (UUIDs)*, 2024.

[8] T. Bray, RFC 8259, *The JavaScript Object Notation (JSON) Data Interchange Format*, 2017.

[9] Android Developers, API reference, `android.bluetooth.le.BluetoothLeAdvertiser`.

[10] Android Developers, *Android Keystore system*.

[11] `btleplug`, a cross-platform Bluetooth Low Energy library for Rust, project documentation.

[12] Microsoft Learn, API reference, `BluetoothLEAdvertisementWatcher`.
