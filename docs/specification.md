# Proximity Logger: A Bluetooth Low Energy System for Recording Who Is Near

*Project specification, version 2.0*

Desktop application (Sentinel) and Android application (Beacon)

Proximity Logger project · prototype

30 December 2026

## Abstract

Proximity Logger records when registered people, each carrying an Android phone, come near one computer and when they leave. The phone broadcasts an authenticated, changing identity over Bluetooth Low Energy; a desktop application hears it, decides presence from signal strength over time, and keeps a permanent local history. This document states the purpose and scope of the system, its actors, its functional and non-functional requirements, its architecture and data, and how far it has been tested. The wire protocol is specified in a companion paper [1].

**Keywords:** requirements; proximity logging; Bluetooth Low Energy; presence detection; prototype

## Contents

- [1 Introduction](#1-introduction)
  - [1.1 Purpose](#11-purpose)
  - [1.2 Scope](#12-scope)
  - [1.3 Terms and requirement language](#13-terms-and-requirement-language)
- [2 System overview](#2-system-overview)
  - [2.1 Context](#21-context)
  - [2.2 Actors and uses](#22-actors-and-uses)
  - [2.3 Technology](#23-technology)
  - [2.4 Architecture](#24-architecture)
- [3 Functional requirements: desktop](#3-functional-requirements-desktop)
  - [3.1 Registration](#31-registration)
  - [3.2 Presence](#32-presence)
  - [3.3 Invalid broadcasts and blacklist](#33-invalid-broadcasts-and-blacklist)
  - [3.4 Interruptions](#34-interruptions)
  - [3.5 Screens and behaviour](#35-screens-and-behaviour)
- [4 Functional requirements: phone](#4-functional-requirements-phone)
- [5 Non-functional requirements](#5-non-functional-requirements)
  - [5.1 Limitations accepted](#51-limitations-accepted)
- [6 Data](#6-data)
- [7 Verification](#7-verification)
  - [7.1 Evidence from real hardware](#71-evidence-from-real-hardware)
- [References](#references)

## 1 Introduction

### 1.1 Purpose

The system answers one question, *which registered people were near this computer, and when*, without accounts, a server or an internet connection. It is a prototype, built to learn whether ordinary phones can be logged reliably this way.

It is **not** a security product. It must not be used for access control, unlocking or proof that someone attended.

### 1.2 Scope

**Table 1.** What version 2 includes and excludes.

| In scope | Out of scope |
| --- | --- |
| Desktop app for macOS, Windows and Linux, on one laptop | iPhones |
| Android phone app (Android 8.0 or later) | A shared server, or several laptops sharing data |
| Registration by QR code, authenticated | Any authentication beyond the protocol |
| Live view, history, users, alerts, settings | Notifications on arrival or departure |
| At least 1000 registered phones in one room | Automatic deletion, export, or deleting users |
| A status sent back to the phone | Recording phones that are not registered; history on the phone |

### 1.3 Terms and requirement language

**Table 2.** Terms used in this document.

| Term | Meaning |
| --- | --- |
| Master | The computer running the desktop app; the source of truth |
| Operator | The person who uses the desktop app (the administrator) |
| User | A named person in the records, who carries a registered phone |
| Device ID | A 6-byte number naming one registration |
| Sighting | One received broadcast, with its signal strength and time |
| Visit | The time from an arrival to a departure or an interruption |
| RSSI | Received signal strength in dBm. It is not a distance and is never shown as metres |

**Must** marks a requirement and **should** a strong preference.

## 2 System overview

### 2.1 Context

![Figure](images/specification/01.png)

**Figure 1.** The system and the people around it.

### 2.2 Actors and uses

![Figure](images/specification/02.png)

**Figure 2.** Use cases. The person being registered takes part only in registration.

### 2.3 Technology

**Table 3.** Technology chosen for each part.

| Part | Desktop app | Phone app |
| --- | --- | --- |
| Language | Rust (core), TypeScript (screens) | Kotlin |
| Interface | Tauri 2 with Svelte [2] | Jetpack Compose [3] |
| Bluetooth | `btleplug`; Windows’ own watcher for scanning [4] | Android’s own interfaces |
| Storage | SQLite, bundled [5] | One JSON file; keys in Android Keystore |
| QR code | Shown on screen | CameraX and ML Kit, model included |

### 2.4 Architecture

![Figure](images/specification/03.png)

**Figure 3.** Modules of the two applications. Only the Bluetooth link joins them.

On both sides the protocol code has no input, output or screen code. The desktop engine takes the time from an injected clock, so that hours of behaviour can be tested in seconds, and a simulator in development builds stands in for phones.

## 3 Functional requirements: desktop

### 3.1 Registration

**Table 4.** Registration requirements.

| No. | The desktop app must |
| --- | --- |
| D1 | Let the operator add a user by name, or re-register an existing user |
| D2 | Make a new, never used device ID and secret, and show them as a QR code with a 2-minute countdown and a cancel button |
| D3 | Show the 6-digit check number with **Matches** and **Does not match**, and register nothing before **Matches** |
| D4 | On **Matches**, activate the new phone and blacklist the user’s old one in one transaction |
| D5 | Allow one registration at a time and at most one live phone for each user |

![Figure](images/specification/04.png)

**Figure 4.** The check-number dialog. Example data.

### 3.2 Presence

Presence is decided from the **smoothed signal**: the mean of the readings of the last 30 seconds. Two thresholds and two timers keep a phone at the edge of range from flickering.

![Figure](images/specification/05.png)

**Figure 5.** Presence over one visit.

**Table 5.** Presence settings.

| Setting | Default | Allowed | Meaning |
| --- | --- | --- | --- |
| `enter_rssi` | -70 dBm | -100 to -20 | Signal needed to begin arriving |
| `enter_seconds` | 5 s | 1 to 60 | How long it must hold, with at least 3 readings |
| `leave_rssi` | -80 dBm | -100 to -20 | Signal that still counts as here; below `enter_rssi` |
| `leave_seconds` | 180 s | 5 to 3600 | Silence or weak signal before departure |

**Table 6.** Presence requirements.

| No. | The desktop app must |
| --- | --- |
| D6 | Record the arrival time as the **start** of the period that qualified, and the departure time as the **last** sighting in range |
| D7 | Apply changed settings at once, without ending visits, and save the four values together |
| D8 | Never convert signal strength to distance |

### 3.3 Invalid broadcasts and blacklist

**Table 7.** Requirements for wrong codes and blocked phones.

| No. | The desktop app must |
| --- | --- |
| D9 | Let a wrong or expired code change no presence, status or visit, and never answer it |
| D10 | Alert on persistent invalid broadcasts, and show "Phone clock is wrong" when that is the cause |
| D11 | Make blacklisting permanent; **Block now** asks first and ends the visit at once |
| D12 | Send `replaced` to a blacklisted phone that is heard, highlight it, and never log it as present |

### 3.4 Interruptions

A visit that the computer could not observe to its end is marked **Interrupted**, never guessed.

**Table 8.** Interruptions and how they are recorded.

| Event | Detected by | Record |
| --- | --- | --- |
| Quit, Bluetooth off, adapter error | Directly | Scanning stopped, at that moment |
| Computer sleeps | Wall clock jumps forward more than 15 s | Stopped at the last sign of life, then started |
| Clock set back | Wall clock jumps back more than 5 s | The same |
| Crash | At start, scanning was never stopped | Stopped at the last sign of life |

### 3.5 Screens and behaviour

**Table 9.** The screens of the desktop app.

| No. | Screen or behaviour | Content |
| --- | --- | --- |
| D13 | Live | Each user’s state, signal and time last heard; a banner when not scanning |
| D14 | History | One row per visit, newest first; filters by user and date; loaded in pages |
| D15 | Users and Alerts | Add, rename, re-register, block; past IDs; invalid broadcasts and blocked phones |
| D16 | Settings and tray | Presence values with live readings; closing hides the window; one running copy |

![Figure](images/specification/06.png)

**Figure 6.** The Live screen.

![Figure](images/specification/07.png)

**Figure 7.** The Users screen, a tree in which each user opens to show their phones.

## 4 Functional requirements: phone

The phone app has three jobs: scan the code, broadcast the identity reliably, and show the status. It decides nothing about distance, presence or history.

**Table 10.** Phone requirements.

| No. | The phone app must |
| --- | --- |
| P1 | Scan the QR code, validate it, and ask before replacing an existing registration |
| P2 | Perform the key exchange and show the check number to compare |
| P3 | Broadcast from a foreground service, with the screen locked and with no screen open |
| P4 | Change the code at every 15-minute boundary, also while idle |
| P5 | Resume after a reboot (once unlocked), an app update and Bluetooth off and on |
| P6 | Accept a status only with a correct tag and a newer counter, and save it before showing it |
| P7 | Show one of four states, with when the status was received; "replaced" must be unmistakable |
| P8 | Say plainly that a computer can log when the phone is near, and never hide that it broadcasts |
| P9 | Keep nothing across a reinstall or a move to another phone |
| P10 | Request only the permissions it needs, explain each, and warn while battery optimisation may stop it |

![Figure](images/specification/08.png)

**Figure 8.** The states shown on the phone.

| ![Figure](images/specification/09.png) | ![Figure](images/specification/10.png) | ![Figure](images/specification/11.png) |
| :---: | :---: | :---: |

**Figure 9.** The phone app: waiting with the check number, registered, and no longer registered.

**Table 11.** Android permissions.

| Permission | Why |
| --- | --- |
| Nearby devices (`BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT`) | Broadcasting and serving status |
| Camera | Reading the QR code |
| Notifications | The service’s ongoing notification; broadcasting works without it |
| Battery optimisation exemption | Staying reliable, especially on Samsung phones |
| Foreground service, start at boot, wake lock | Keeping the broadcast running |

No location permission and no scanning permission are requested: the phone never scans.

## 5 Non-functional requirements

**Table 12.** Qualities the system must have.

| No. | Quality | Requirement |
| --- | --- | --- |
| N1 | Offline | Neither app needs the internet; no analytics, telemetry or crash reporting |
| N2 | Privacy | Unregistered phones are never stored or reported |
| N3 | Secrets | Keys and secrets never appear in a log, a screen or an error message |
| N4 | Capacity | 1000 registered phones in one room; one second of work for 1000 sightings takes under 1 s |
| N5 | Integrity | History is never changed or deleted by the app; times are UTC with milliseconds |
| N6 | Renaming | Product names are changeable by configuration alone |

### 5.1 Limitations accepted

**Table 13.** Known limitations of the design.

| Limitation | Consequence |
| --- | --- |
| Replay | A copied broadcast works for up to 30 minutes, or 45 if the phone’s clock is ahead |
| Relay | A broadcast forwarded live from elsewhere is not detected |
| Lending | The history follows the phone, not the person |
| The laptop | Whoever can read the database can read the keys |
| Tracking | The device ID is broadcast openly |
| Jamming | Radio interference can make phones seem away |

## 6 Data

![Figure](images/specification/12.png)

**Figure 10.** The master’s database (SQLite).

**Table 14.** Event types. Events are only ever added.

| Type | Written when |
| --- | --- |
| `registered`, `blacklisted` | A phone is activated, or retired |
| `enter`, `leave` | A visit begins or ends |
| `invalid_seen`, `blacklisted_seen` | Invalid broadcasts, or a blocked phone, are heard |
| `scan_started`, `scan_stopped` | Observation begins or is interrupted |

On the phone, one file holds the device ID, status, times, the last status counter and any pending registration. Its keys are in Android Keystore and cannot be exported. Backup and device transfer are switched off.

## 7 Verification

Automated tests use a simulator and a controlled clock. Behaviour over a real radio was tested by hand with an Apple Silicon Mac (M2) and a Samsung Galaxy S24.

**Table 15.** Acceptance tests of the desktop app.

| No. | Test | State |
| --- | --- | --- |
| 1–2 | Frame test vectors; foreign UUIDs ignored | Automated |
| 3–5 | Registration succeeds only as specified; time-out keeps the old phone; re-registration is one transaction | Automated |
| 6 | Wrong, expired and older codes change nothing | Automated |
| 7–8 | 1000 phones; blacklisted phones never present | Automated |
| 9–13 | No flicker; departure time; settings; sleep and crash; history across phones | Automated |
| 14 | Renaming keeps existing data | Automated |
| 15 | Real phone: register, walk away, return, two visits (run with a 60 s leave time, not 180 s) | Partly |
| 16 | Real phone: a copied broadcast is refused after 45 minutes | Not tested |

**Table 16.** Acceptance tests of the phone app.

| No. | Test | State |
| --- | --- | --- |
| 1–6 | Vectors, QR and status parsing, keeping the old ID, saved state, screen texts | Automated |
| 7 | Broadcasting continues after swipe-away, reboot, update, Bluetooth off and on (emulator only) | Partly |
| 9 | A status written while locked arrives (the write was seen; the notification was not recorded) | Partly |
| 10–11 | Reinstall leaves nothing; two phones on one code register at most one | Not tested |
| 12 | Renaming installs over the old version with state intact | Not tested |

### 7.1 Evidence from real hardware

Tests on 30 December 2026 showed registration, status delivery, blocking and registering again, two code changes with the screen off, and one walk out of range and back recorded as two visits. The following have not been tested:

- a departure after the default 180 seconds, and a departure on silence rather than weak signal;
- reboot, app update and Bluetooth off and on while registered; a long or overnight lock;
- a locked phone heard continuously for several hours;
- more than one real phone, and 1000 phones in one room;
- the computer sleeping, and the desktop app on Windows or Linux.

## References

[1] Proximity Logger project, *A Rotating-Code Protocol for Proximity Logging over Bluetooth Low Energy*, 2026 ([protocol.md](protocol.md)).

[2] Tauri Programme, *Tauri 2* documentation; Svelte documentation.

[3] Android Developers, *Jetpack Compose* documentation.

[4] `btleplug` project documentation; Microsoft Learn, `BluetoothLEAdvertisementWatcher`.

[5] SQLite documentation, *Write-Ahead Logging* and *Foreign Key Support*.
