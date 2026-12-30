"""The project specification. Requirements follow desktop-spec.md and mobile-spec.md, version 2.0;
verification states follow the two READMEs."""
import os

import diagrams as d
from paper import Paper

SHOTS = os.path.join(os.path.dirname(os.path.abspath(__file__)), 'shots')


def _shot(name):
    return os.path.join(SHOTS, name + '.png')


def _context():
    return d.flow('s-context', {
        'user': (10, 20, 170, 60, 'Registered person\nwith a phone', 'neutral'),
        'phone': (10, 170, 170, 70, 'Phone app\n(Beacon)', 'pending'),
        'desk': (370, 170, 180, 70, 'Desktop app\n(Sentinel), the master', 'good'),
        'db': (730, 170, 160, 70, 'Local database', 'neutral'),
        'op': (375, 20, 170, 60, 'Operator', 'neutral'),
    }, [('user', 'phone', 'scans a code once'), ('phone', 'desk', 'identity, every second'),
        ('desk', 'phone', 'signed status'), ('desk', 'db', 'history'), ('op', 'desk', 'registers,\nreads')],
        width=900, height=260)


def _architecture():
    body = d._text(230, 24, 'Desktop app', '#0f4d27', weight='bold', size=18)
    body += d._text(720, 24, 'Phone app', '#0d3b73', weight='bold', size=18)
    for y, text, tone in ((40, 'Screens: Svelte, TypeScript', 'neutral'), (100, 'commands and events', 'neutral'),
                          (160, 'engine: registration, codes,\npresence, blacklist', 'good'),
                          (240, 'protocol   |   store: SQLite', 'good'),
                          (300, 'transport: Bluetooth or simulator', 'good')):
        body += d._box(30, y, 400, 68 if '\n' in text else 48, text, tone, 'normal')
    for y, text, tone in ((40, 'ui: Jetpack Compose screens', 'neutral'), (100, 'state: state.json, Keystore keys', 'pending'),
                          (160, 'BroadcastService:\nadvertiser and GATT server', 'pending'),
                          (240, 'protocol: plain Kotlin', 'pending'), (300, 'receivers: reboot and update', 'pending')):
        body += d._box(520, y, 400, 68 if '\n' in text else 48, text, tone, 'normal')
    body += d.line(432, 324, 518, 195, '#555', '5 4', True) + d._text(475, 262, 'BLE', size=15)
    return d.raw('s-architecture', 950, 362, body)


def _usecases():
    body = d.rect(230, 8, 440, 344, 'FAFAFA') + d._text(450, 32, 'Proximity Logger', weight='bold')
    cases = ['Register a phone', 'See who is here', 'Review history', 'Re-register or block', 'Tune presence settings']
    ys = [72, 126, 180, 234, 288]
    for y, text in zip(ys, cases):
        body += f'<ellipse cx="450" cy="{y}" rx="150" ry="22" fill="#E7EAF0" stroke="#777"/>' + d._text(450, y + 5, text)
    body += d._box(20, 160, 130, 44, 'Operator', 'good') + d._box(750, 50, 130, 44, 'Person', 'pending')
    for y in ys:
        body += d.line(150, 182, 300, y, '#888')
    body += d.line(750, 72, 600, 72, '#888')
    return d.raw('s-usecases', 900, 360, body)


def _presence():
    def y(dbm):
        return 50 + (-40 - dbm) * 5

    signal = [(70, -95), (150, -82), (230, -66), (300, -55), (380, -60), (450, -68),
              (520, -76), (580, -84), (660, -93), (740, -96), (860, -97)]
    entered, left, decided = 210, 550, 750
    body = d.rect(entered, 50, left - entered, 300, 'E3F5E9', 'none')
    body += d.line(70, y(-70), 870, y(-70), '#17663a', '7 5') + d.line(70, y(-80), 870, y(-80), '#a4262c', '7 5')
    body += ('<polyline fill="none" stroke="#254678" stroke-width="3" points="'
             + ' '.join(f'{x},{y(v)}' for x, v in signal) + '"/>')
    body += d.line(70, 350, 870, 350, '#444') + d.line(70, 50, 70, 350, '#444')
    body += d._text(62, y(-70) + 5, '-70', anchor='end') + d._text(62, y(-80) + 5, '-80', anchor='end')
    body += d._text(40, 40, 'dBm') + d._text(870, 375, 'time', anchor='end')
    body += d._text(875, y(-70) - 8, 'enter_rssi', '#17663a', 'end')
    body += d._text(875, y(-80) - 8, 'leave_rssi', '#a4262c', 'end')
    body += d._text((entered + left) / 2, 80, 'PRESENT', '#0f4d27', weight='bold', size=18)
    body += d.line(entered, 50, entered, 350, '#17663a') + d.line(left, 50, left, 350, '#a4262c')
    body += d.line(decided, 50, decided, 350, '#666', '3 4')
    body += d._text(entered, 374, 'enter time', weight='bold') + d._text(left, 374, 'leave time', weight='bold')
    body += d._text(decided, 374, 'decision')
    body += d._text(entered, 24, 'recorded once above\nthe line for enter_seconds', size=14)
    body += d.line(left, 135, decided, 135, '#444', '', True)
    body += d._text((left + decided) / 2, 122, 'leave_seconds', size=14)
    return d.raw('s-presence', 900, 390, body)


def _phone_states():
    return d.flow('s-states', {
        'un': (5, 40, 135, 60, 'Not registered', 'neutral'),
        'wait': (250, 40, 135, 60, 'Waiting for\nconfirmation', 'pending'),
        'act': (495, 40, 135, 60, 'Registered', 'good'),
        'rep': (760, 40, 135, 60, 'No longer\nregistered', 'bad'),
        'again': (495, 220, 135, 60, 'Waiting for\nconfirmation', 'pending'),
    }, [('un', 'wait', 'code scanned'), ('wait', 'act', 'signed active'), ('act', 'rep', 'signed replaced'),
        ('rep', 'again', 'new code'), ('again', 'act', 'signed active')], width=900, height=295)


def _data():
    def entity(x, y, name, fields):
        h = 36 + 21 * len(fields)
        out = d.rect(x, y, 240, h, 'FFFFFF') + d.rect(x, y, 240, 30, 'E7EAF0') + d._text(x + 120, y + 21, name, weight='bold')
        for i, field in enumerate(fields):
            out += d._text(x + 12, y + 50 + 21 * i, field, anchor='start', size=15)
        return out

    body = entity(20, 20, 'users', ['id (key)', 'name', 'created_at'])
    body += entity(330, 20, 'devices', ['id: device ID (key)', 'user_id', 'status', 'key_adv, key_status',
                                        'status_counter, last_slot', 'delivered_status', 'last_seen_at'])
    body += entity(640, 20, 'events', ['id (key)', 'device_id (may be empty)', 'type', 'rssi', 'at'])
    body += entity(20, 150, 'settings', ['key, value, updated_at']) + entity(20, 230, 'app_state', ['key, value'])
    body += d.line(260, 62, 330, 62) + d._text(295, 54, '1 : n', size=14)
    body += d.line(570, 62, 640, 62) + d._text(605, 54, '1 : n', size=14)
    return d.raw('s-data', 900, 300, body)


def _milestones():
    rows = [('Desktop', ['0 feasibility', '1 protocol, store,\nengine', '2 screens', '3 tray,\ninterruptions',
                         '4 scanning,\nregistration', '5 status', '6 other\nsystems'],
             ['bad', 'good', 'good', 'good', 'good', 'good', 'bad']),
            ('Phone', ['0 feasibility', '1 protocol,\nstate', '2 screens', '3 registration', '4 restarts',
                       '5 permissions', '6 end to end'],
             ['bad', 'good', 'good', 'good', 'pending', 'pending', 'pending'])]
    body = ''
    for r, (name, steps, tones) in enumerate(rows):
        y = 10 + r * 80
        body += d._text(10, y + 36, name, anchor='start', weight='bold')
        for i, (step, tone) in enumerate(zip(steps, tones)):
            body += d._box(92 + i * 116, y, 110, 60, step, tone, 'normal')
    for x, tone, text in ((110, 'good', 'built and tried'), (330, 'pending', 'built, partly tried'), (600, 'bad', 'not passed or not done')):
        body += d.rect(x, 178, 18, 14, d.TONES[tone][0]) + d._text(x + 26, 191, text, anchor='start', size=14)
    return d.raw('s-milestones', 910, 200, body)


def build(path):
    doc = Paper()
    doc.title('Proximity Logger: A Bluetooth Low Energy System for Recording Who Is Near',
              'Project specification, version 2.0',
              ['Desktop application (working name Sentinel) and Android application (working name Beacon)',
               'Proximity Logger project · prototype', '30 December 2026'])
    doc.abstract([
        'Proximity Logger records when registered people, each carrying an Android phone, come near one '
        'computer and when they leave. The phone broadcasts an authenticated, changing identity over Bluetooth '
        'Low Energy; a desktop application hears it, decides presence from signal strength over time, and '
        'keeps a permanent local history. This document states the purpose and scope of the system, its '
        'actors, its functional and non-functional requirements, its architecture and data, and how far it '
        'has been verified. The wire protocol is specified in a companion paper [3].',
    ], 'requirements; proximity logging; Bluetooth Low Energy; presence detection; prototype')
    doc.contents()

    doc.h(1, 'Introduction', new_page=True)
    doc.h(2, 'Purpose')
    doc.p('The system answers one question, *which registered people were near this computer, and when*, '
          'without accounts, a server or an internet connection. It is a prototype, built to learn whether '
          'ordinary phones can be logged reliably this way.')
    doc.p('It is **not** a security product. It must not be used for access control, unlocking or proof that '
          'someone attended.')
    doc.h(2, 'Scope')
    doc.table('What version 2 includes and excludes.', ['In scope', 'Out of scope'], [
        ['Desktop app for macOS, Windows and Linux, on one laptop', 'iPhones'],
        ['Android phone app (Android 8.0 or later)', 'A shared server, or several laptops sharing data'],
        ['Registration by QR code, authenticated', 'Any authentication beyond the protocol'],
        ['Live view, history, users, alerts, settings', 'Notifications on arrival or departure'],
        ['At least 1000 registered phones in one room', 'Automatic deletion, export, or deleting users'],
        ['A status sent back to the phone', 'Recording phones that are not registered; history on the phone'],
    ], [0.5, 0.5])
    doc.h(2, 'Terms and requirement language')
    doc.table('Terms used in this document.', ['Term', 'Meaning'], [
        ['Master', 'The computer running the desktop app; the source of truth'],
        ['Operator', 'The person who uses the desktop app (the administrator)'],
        ['User', 'A named person in the records, who carries a registered phone'],
        ['Device ID', 'A 6-byte number naming one registration'],
        ['Sighting', 'One received broadcast, with its signal strength and time'],
        ['Visit', 'The time from an arrival to a departure or an interruption'],
        ['RSSI', 'Received signal strength in dBm. It is not a distance and is never shown as metres'],
    ], [0.18, 0.82])
    doc.p('**Must** marks a requirement and **should** a strong preference. A requirement found to be '
          'impossible or wrong is reported to the project owner, not worked around.')

    doc.h(1, 'System overview')
    doc.h(2, 'Context')
    doc.figure('The system and the people around it.', _context())
    doc.h(2, 'Actors and uses')
    doc.figure('Use cases. The person being registered takes part only in registration.', _usecases())
    doc.h(2, 'Technology')
    doc.table('Technology chosen for each part.', ['Part', 'Desktop app', 'Phone app'], [
        ['Language', 'Rust (core), TypeScript (screens)', 'Kotlin'],
        ['Interface', 'Tauri 2 with Svelte [4]', 'Jetpack Compose [5]'],
        ['Bluetooth', '`btleplug`; Windows\u2019 own watcher for scanning [6]', 'Android\u2019s own interfaces'],
        ['Storage', 'SQLite, bundled [7]', 'One JSON file; keys in Android Keystore'],
        ['QR code', 'Shown on screen', 'CameraX and ML Kit, model included'],
    ], [0.16, 0.45, 0.39])
    doc.h(2, 'Architecture')
    doc.figure('Modules of the two applications. Only the Bluetooth link joins them.', _architecture())
    doc.p('On both sides the protocol code has no input, output or screen code. The desktop engine takes the '
          'time from an injected clock, so that hours of behaviour can be tested in seconds, and a simulator '
          'in development builds stands in for phones.')

    doc.h(1, 'Functional requirements: desktop', new_page=True)
    doc.h(2, 'Registration')
    doc.table('Registration requirements.', ['No.', 'The desktop app must'], [
        ['D1', 'Let the operator add a user by name, or re-register an existing user'],
        ['D2', 'Make a new, never used device ID and secret, and show them as a QR code with a 2-minute countdown and a cancel button'],
        ['D3', 'Show the 6-digit check number with **Matches** and **Does not match**, and register nothing before **Matches**'],
        ['D4', 'On **Matches**, activate the new phone and blacklist the user\u2019s old one in one transaction'],
        ['D5', 'Allow one registration at a time and at most one live phone for each user'],
    ], [0.09, 0.91])
    doc.figure('The check-number dialog. Names and numbers in the screenshots are made up.', _shot('number'), 9.5)
    doc.h(2, 'Presence')
    doc.p('Presence is decided from the **smoothed signal**: the mean of the readings of the last 30 seconds. '
          'Two thresholds and two timers keep a phone at the edge of range from flickering.')
    doc.figure('Presence over one visit.', _presence())
    doc.table('Presence settings.', ['Setting', 'Default', 'Allowed', 'Meaning'], [
        ['`enter_rssi`', '-70 dBm', '-100 to -20', 'Signal needed to begin arriving'],
        ['`enter_seconds`', '5 s', '1 to 60', 'How long it must hold, with at least 3 readings'],
        ['`leave_rssi`', '-80 dBm', '-100 to -20', 'Signal that still counts as here; below `enter_rssi`'],
        ['`leave_seconds`', '180 s', '5 to 3600', 'Silence or weak signal before departure'],
    ], [0.22, 0.13, 0.18, 0.47])
    doc.table('Presence requirements.', ['No.', 'The desktop app must'], [
        ['D6', 'Record the arrival time as the **start** of the period that qualified, and the departure time as the **last** sighting in range'],
        ['D7', 'Apply changed settings at once, without ending visits, and save the four values together'],
        ['D8', 'Never convert signal strength to distance'],
    ], [0.09, 0.91])
    doc.h(2, 'Invalid broadcasts and blacklist')
    doc.table('Requirements for wrong codes and blocked phones.', ['No.', 'The desktop app must'], [
        ['D9', 'Let a wrong or expired code change no presence, status or visit, and never answer it'],
        ['D10', 'Alert on persistent invalid broadcasts, and show "Phone clock is wrong" when that is the cause'],
        ['D11', 'Make blacklisting permanent; **Block now** asks first and ends the visit at once'],
        ['D12', 'Send `replaced` to a blacklisted phone that is heard, highlight it, and never log it as present'],
    ], [0.09, 0.91])
    doc.h(2, 'Interruptions')
    doc.p('A visit that the computer could not observe to its end is marked **Interrupted**, never guessed.')
    doc.table('Interruptions and how they are recorded.', ['Event', 'Detected by', 'Record'], [
        ['Quit, Bluetooth off, adapter error', 'Directly', 'Scanning stopped, at that moment'],
        ['Computer sleeps', 'Wall clock jumps forward more than 15 s', 'Stopped at the last sign of life, then started'],
        ['Clock set back', 'Wall clock jumps back more than 5 s', 'The same'],
        ['Crash', 'At start, scanning was never stopped', 'Stopped at the last sign of life'],
    ], [0.3, 0.34, 0.36])
    doc.h(2, 'Screens and behaviour')
    doc.table('The screens of the desktop app.', ['No.', 'Screen or behaviour', 'Content'], [
        ['D13', 'Live', 'Each user\u2019s state, signal and time last heard; a banner when not scanning'],
        ['D14', 'History', 'One row per visit, newest first; filters by user and date; loaded in pages'],
        ['D15', 'Users and Alerts', 'Add, rename, re-register, block; past IDs; invalid broadcasts and blocked phones'],
        ['D16', 'Settings and tray', 'Presence values with live readings; closing hides the window; one running copy'],
    ], [0.09, 0.22, 0.69])
    doc.figure('The Live screen.', _shot('live'), 14.5)
    doc.figure('The Users screen, a tree in which each user opens to show their phones.', _shot('users'), 14.5)

    doc.h(1, 'Functional requirements: phone', new_page=True)
    doc.p('The phone app has three jobs: scan the code, broadcast the identity reliably, and show the status. '
          'It decides nothing about distance, presence or history.')
    doc.table('Phone requirements.', ['No.', 'The phone app must'], [
        ['P1', 'Scan the QR code, validate it, and ask before replacing an existing registration'],
        ['P2', 'Perform the key exchange and show the check number to compare'],
        ['P3', 'Broadcast from a foreground service, with the screen locked and with no screen open'],
        ['P4', 'Change the code at every 15-minute boundary, also while idle'],
        ['P5', 'Resume after a reboot (once unlocked), an app update and Bluetooth off and on'],
        ['P6', 'Accept a status only with a correct tag and a newer counter, and save it before showing it'],
        ['P7', 'Show one of four states, with when the status was received; "replaced" must be unmistakable'],
        ['P8', 'Say plainly that a computer can log when the phone is near, and never hide that it broadcasts'],
        ['P9', 'Keep nothing across a reinstall or a move to another phone'],
        ['P10', 'Request only the permissions it needs, explain each, and warn while battery optimisation may stop it'],
    ], [0.09, 0.91])
    doc.figure('The states shown on the phone.', _phone_states())
    doc.figure_row('The phone app: waiting with the check number, registered, and no longer registered.',
                   [_shot('phone-number'), _shot('phone-registered'), _shot('phone-ended')], 4.7)
    doc.table('Android permissions.', ['Permission', 'Why'], [
        ['Nearby devices (`BLUETOOTH_ADVERTISE`, `BLUETOOTH_CONNECT`)', 'Broadcasting and serving status'],
        ['Camera', 'Reading the QR code'],
        ['Notifications', 'The service\u2019s ongoing notification; broadcasting works without it'],
        ['Battery optimisation exemption', 'Staying reliable, especially on Samsung phones'],
        ['Foreground service, start at boot, wake lock', 'Keeping the broadcast running'],
    ], [0.52, 0.48])
    doc.p('No location permission and no scanning permission are requested: the phone never scans.')

    doc.h(1, 'Non-functional requirements')
    doc.table('Qualities the system must have.', ['No.', 'Quality', 'Requirement'], [
        ['N1', 'Offline', 'Neither app needs the internet; no analytics, telemetry or crash reporting'],
        ['N2', 'Privacy', 'Unregistered phones are never stored or reported'],
        ['N3', 'Secrets', 'Keys and secrets never appear in a log, a screen or an error message'],
        ['N4', 'Capacity', '1000 registered phones in one room; one second of work for 1000 sightings takes under 1 s'],
        ['N5', 'Integrity', 'History is never changed or deleted by the app; times are UTC with milliseconds'],
        ['N6', 'Renaming', 'Both product names are temporary and changeable by configuration alone'],
        ['N7', 'Honesty', 'The system is never described as secure or as proof of attendance'],
    ], [0.09, 0.17, 0.74])
    doc.h(2, 'Limitations accepted')
    doc.table('Known limitations of the design.', ['Limitation', 'Consequence'], [
        ['Replay', 'A copied broadcast works for up to 30 minutes, or 45 if the phone\u2019s clock is ahead'],
        ['Relay', 'A broadcast forwarded live from elsewhere is not detected'],
        ['Lending', 'The history follows the phone, not the person'],
        ['The laptop', 'Whoever can read the database can read the keys'],
        ['Tracking', 'The device ID is broadcast openly'],
        ['Jamming', 'Radio interference can make phones seem away'],
    ], [0.18, 0.82])

    doc.h(1, 'Data')
    doc.figure('The master\u2019s database (SQLite, schema version 2).', _data())
    doc.table('Event types. Events are only ever added.', ['Type', 'Written when'], [
        ['`registered`, `blacklisted`', 'A phone is activated, or retired'],
        ['`enter`, `leave`', 'A visit begins or ends'],
        ['`invalid_seen`, `blacklisted_seen`', 'Invalid broadcasts, or a blocked phone, are heard'],
        ['`scan_started`, `scan_stopped`', 'Observation begins or is interrupted'],
        ['`conflict`', 'Version 1 only; old rows stay readable'],
    ], [0.38, 0.62])
    doc.p('On the phone, one file holds the device ID, status, times, the last status counter and any pending '
          'registration. Its keys are in Android Keystore and cannot be exported. Backup and device transfer '
          'are switched off.')

    doc.h(1, 'Verification')
    doc.p('Automated tests use a simulator and a controlled clock. Behaviour of a real radio can only be '
          'confirmed by a person; test devices are an Apple Silicon Mac (M2) and a Samsung Galaxy S24.')
    yes, part, no = ('Passed', 'good'), ('Partly', 'pending'), ('Not tested', 'bad')
    auto = ('Automated', 'good')
    doc.table('Acceptance tests of the desktop app.', ['No.', 'Test', 'State'], [
        ['1\u20132', 'Frame test vectors; foreign UUIDs ignored', auto],
        ['3\u20135', 'Registration succeeds only as specified; time-out keeps the old phone; re-registration is one transaction', auto],
        ['6', 'Wrong, expired and older codes change nothing', auto],
        ['7\u20138', '1000 phones; blacklisted phones never present', auto],
        ['9\u201313', 'No flicker; departure time; settings; sleep and crash; history across phones', auto],
        ['14', 'Renaming keeps existing data', auto],
        ['15', 'Real phone: register, walk away, return, two visits (run with a 60 s leave time, not 180 s)', part],
        ['16', 'Real phone: a copied broadcast is refused after 45 minutes', no],
    ], [0.09, 0.74, 0.17])
    doc.table('Acceptance tests of the phone app.', ['No.', 'Test', 'State'], [
        ['1\u20136', 'Vectors, QR and status parsing, keeping the old ID, saved state, screen texts', auto],
        ['7', 'Broadcasting continues after swipe-away, reboot, update, Bluetooth off and on (emulator only)', part],
        ['8', 'A stopped phone stays stopped (superseded: there is no Stop button)', ('Superseded', 'neutral')],
        ['9', 'A status written while locked arrives (the write was seen; the notification was not recorded)', part],
        ['10\u201311', 'Reinstall leaves nothing; two phones on one code register at most one', no],
        ['12', 'Renaming installs over the old version with state intact', no],
    ], [0.09, 0.74, 0.17])
    doc.h(2, 'Evidence from real hardware')
    doc.p('On 30 December 2026, with the Mac and the S24, the logs show registration, status delivery, '
          'blocking and registering again, two code changes with the screen off, and one walk out of range '
          'and back recorded as two visits. The following remain unproven:')
    doc.bullets([
        'a departure after the default 180 seconds, and a departure on silence rather than weak signal;',
        'reboot, app update and Bluetooth off and on while registered; a long or overnight lock;',
        'more than one real phone, and 1000 phones in one room (both tests dropped for lack of devices);',
        'the computer sleeping (postponed by the owner); Windows has not been built, Linux is untested.',
    ])

    doc.h(1, 'Project conduct')
    doc.h(2, 'Milestones')
    doc.figure('Order of work and state of each milestone.', _milestones())
    doc.p('The feasibility milestone, a phone heard for 3 hours while locked with no gap of 60 seconds, was '
          '**not passed**: the owner chose not to run the long test.')
    doc.h(2, 'Decisions and departures')
    doc.table('Changes agreed with the project owner since the specifications were first written.', ['Change', 'Reason'], [
        ['Protocol version 2 replaces version 1, and conflicts no longer exist', 'Authentication and capacity'],
        ['Windows scans with its own advertisement watcher', 'The library reports a phone\u2019s UUID there only once'],
        ['A clock set backwards interrupts scanning', 'So that a visit never ends before it began'],
        ['The phone has no Start or Stop button', 'A registered phone broadcasts whenever it can'],
        ['Phone messages say "your administrator" and do not name the desktop app', 'Written for the person being registered'],
        ['The phone has an **Info** view with IDs and its event log', 'Support and diagnosis'],
        ['Crowd and long locked-phone tests dropped', 'Lack of devices'],
    ], [0.62, 0.38])
    doc.p('Both specifications remain the normative text. The repository\u2019s shared agent rules still say '
          'that there is no authentication; specification 2.0 replaces that statement.')

    doc.references([
        'Proximity Logger project, *Desktop app specification*, version 2.0, 2026 (`desktop-spec.md`).',
        'Proximity Logger project, *Mobile app specification*, version 2.0, 2026 (`mobile-spec.md`).',
        'Proximity Logger project, *A Rotating-Code Protocol for Proximity Logging over Bluetooth Low Energy*, '
        '2026 (`proximity-logger-protocol.docx`).',
        'Tauri Programme, *Tauri 2* documentation; Svelte documentation.',
        'Android Developers, *Jetpack Compose* documentation.',
        '`btleplug` project documentation; Microsoft Learn, `BluetoothLEAdvertisementWatcher`.',
        'SQLite documentation, *Write-Ahead Logging* and *Foreign Key Support*.',
    ])
    doc.save(path, 'Proximity Logger · Project specification, version 2.0')
