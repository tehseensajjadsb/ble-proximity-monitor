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

## Build requirements

### Desktop app

| Needed | Version | Notes |
| --- | --- | --- |
| [Node.js](https://nodejs.org) | 22.12 or later | With `nvm`, run `nvm use` in `desktop/` |
| [Rust](https://rustup.rs) | Current stable (built with 1.101.0) | Installed with `rustup` |
| Bluetooth adapter | Bluetooth Low Energy | |

Each operating system also needs:

| System | Also install | State |
| --- | --- | --- |
| macOS | Xcode Command Line Tools: `xcode-select --install` | Built and tried on Apple Silicon |
| Windows 10 or later | Visual Studio C++ Build Tools and the MSVC Rust toolchain | Not built or tried |
| Linux | [Tauri's system packages](https://v2.tauri.app/start/prerequisites/), BlueZ and the D-Bus development package (`libdbus-1-dev` on Debian and Ubuntu) | Not built or tried |

### Phone app

| Needed | Version | Notes |
| --- | --- | --- |
| JDK | 17 or later (built with 21) | |
| Android SDK | Platform 37.2 | `ANDROID_HOME` must point to it |
| Gradle | Not needed | The included `gradlew` downloads it |
| Android phone | Android 8.0 or later, able to advertise over Bluetooth Low Energy | An emulator has no radio |

The first build of either app needs the internet to fetch dependencies. The built apps do not.

## Building the desktop app

1. Get the code and the dependencies.

   ```sh
   git clone https://github.com/tehseensajjadsb/ble-proximity-monitor.git
   cd ble-proximity-monitor/desktop
   npm install
   ```

2. Run it.

   ```sh
   npm run tauri dev    # real Bluetooth
   npm run sim          # simulated phones, with separate data
   ```

   On macOS, allow Bluetooth for the terminal in System Settings, under Privacy & Security.

3. Build an installer. Each system builds its own.

   ```sh
   scripts/build-release.sh    # macOS; leaves your folder names out of the app
   npm run tauri build         # Windows and Linux
   ```

   For one Mac app that runs on both Apple Silicon and Intel:

   ```sh
   rustup target add x86_64-apple-darwin
   scripts/build-release.sh --target universal-apple-darwin
   ```

   The results are in `desktop/src-tauri/target/release/bundle/`, or under
   `target/universal-apple-darwin/` for the universal build. The Mac app is not notarised, so
   another Mac asks for confirmation under Privacy & Security before opening it.

More in the [desktop notes](desktop/README.md).

## Building the phone app

1. Install the Android SDK. On a Mac:

   ```sh
   brew install --cask android-commandlinetools
   sdkmanager --licenses
   sdkmanager "platform-tools" "platforms;android-37.2"
   export ANDROID_HOME=/opt/homebrew/share/android-commandlinetools
   ```

   Android Studio's SDK Manager does the same on any system.

2. Build the app.

   ```sh
   cd mobile
   ./gradlew assembleDebug
   ```

   The result is `mobile/app/build/outputs/apk/debug/app-debug.apk`.

3. Turn on USB debugging on the phone, connect it, and install.

   ```sh
   adb install -r app/build/outputs/apk/debug/app-debug.apk
   ```

The APK is a debug build signed with the building computer's key, so a build from another computer
does not install over it: uninstall first, then register the phone again.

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
