# BLE Proximity Logger

Records when registered people, each carrying an Android phone, come near one computer and when they
leave. The phone announces itself over Bluetooth Low Energy; a desktop app hears it, decides who is
near from the signal strength over time, and keeps the history. There is no server, no account and no
internet connection, and no Bluetooth pairing.

> This is a prototype. It must not be used for access control, unlocking or proof that someone
> attended.

![Phone, computer and administrator](docs/images/guide/01.png)

| App | Name in the app | Runs on | Built with |
| --- | --- | --- | --- |
| Desktop | Sentinel | macOS; Windows and Linux untested | Tauri 2, Rust, Svelte, TypeScript, SQLite |
| Phone | Beacon | Android 8.0 or later | Kotlin, Jetpack Compose |

## Documentation

| Document | Read it for | Word copy |
| --- | --- | --- |
| [Guide](docs/guide.md) | Using the two apps, and developer notes | [docx](docs/proximity-logger-documentation.docx) |
| [Specification](docs/specification.md) | Scope, requirements, architecture, data and testing | [docx](docs/proximity-logger-specification.docx) |
| [Protocol](docs/protocol.md) | Frames, registration, keys, status messages and security | [docx](docs/proximity-logger-protocol.docx) |

## How it works

1. The administrator adds a user on the desktop app, which shows a QR code.
2. The phone scans it. The two exchange keys over Bluetooth and both show a six-digit number.
3. The administrator compares the numbers and confirms the match.
4. The phone then broadcasts its ID with a code that changes every 15 minutes.
5. The desktop app records arrivals and departures, and can tell a phone that its registration has
   ended.

## Getting started

### Desktop app

Needs Rust and Node 22.12 or later.

```sh
cd desktop
npm install
npm run tauri dev    # real Bluetooth
npm run sim          # simulated phones, with separate data
```

On macOS, the terminal needs Bluetooth permission. More in the [desktop notes](desktop/README.md).

### Phone app

Needs JDK 17 or later and the Android SDK (platform 37.2), with `ANDROID_HOME` set.

```sh
cd mobile
./gradlew assembleDebug
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

More in the [phone notes](mobile/README.md).

## Tests

```sh
cd desktop && npm run check && npm test && (cd src-tauri && cargo test)
cd mobile && ./gradlew testDebugUnitTest
```

## Status

Registration, status messages, blocking and one walk out of range and back have been tried with an
Apple Silicon Mac and a Samsung Galaxy S24. Long periods with the phone locked, more than one phone,
crowded rooms, and the desktop app on Windows or Linux have not been tested. See
[what has been tested](docs/specification.md#7-verification).

## Security

Broadcasts carry a changing code and status messages are signed, but a live broadcast can be relayed,
a copied one works for up to 45 minutes, and the desktop database holds the keys unencrypted. See the
[security analysis](docs/protocol.md#10-security-analysis).

## Layout

| Folder | Contents |
| --- | --- |
| `desktop/` | Desktop app |
| `mobile/` | Phone app |
| `docs/` | Documentation; `docs/source/` holds the scripts that build it |

The Markdown documents are generated from the Word files: run `python3 to_markdown.py` in
`docs/source/`.
