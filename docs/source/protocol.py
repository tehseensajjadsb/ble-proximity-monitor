"""The protocol paper. Facts follow section 4 of both specifications and the code."""
import diagrams as d
from paper import Paper


def _exchanges():
    return d.sequence('p-overview', ['Phone', 'Master (desktop)', 'Operator'], [
        (1, 2, '1. QR code on screen'),
        (2, 0, '2. scanned by the phone camera'),
        (0, 1, '3. pairing frame (advertisement)'),
        (1, 0, '4. key exchange (GATT)'),
        (1, 2, '5. compare the check number'),
        (0, 1, '6. identity frame, every second'),
        (1, 0, '7. signed status (GATT)'),
    ])


def _packet():
    body = ''
    x = 4
    for w, text, tone in ((100, 'Preamble\n1 byte', 'neutral'), (130, 'Access address\n4 bytes', 'neutral'),
                          (100, 'Header\n2 bytes', 'neutral'), (150, 'Advertiser\naddress, 6 bytes', 'neutral'),
                          (292, 'Advertising data\nat most 31 bytes', 'good'), (120, 'CRC\n3 bytes', 'neutral')):
        body += d._box(x, 8, w - 3, 58, text, tone, 'normal')
        x += w
    body += d.line(484, 66, 4, 118, '#999', '4 4') + d.line(773, 66, 896, 118, '#999', '4 4')
    x = 4
    for w, text, tone in ((70, 'len\n02', 'neutral'), (70, 'type\n01', 'neutral'), (70, 'flags', 'neutral'),
                          (90, 'len\n11', 'pending'), (150, 'type 07\n128-bit UUIDs', 'pending'),
                          (442, 'the frame: 16 bytes', 'good')):
        body += d._box(x, 118, w - 3, 58, text, tone, 'normal')
        x += w
    body += d._text(108, 200, 'flags entry, added by the stack', size=14)
    body += d._text(550, 200, 'service UUID entry, 18 bytes', size=14)
    return d.raw('p-packet', 900, 215, body)


def _slots():
    body = d.line(30, 120, 880, 120, '#444', arrow=True)
    xs = [60, 250, 440, 630, 820]
    for i, x in enumerate(xs):
        body += d.line(x, 112, x, 128, '#444') + d._text(x, 148, f'+{i * 15} min', size=14)
    for x, label, tone in ((60, 'slot s−1', 'neutral'), (250, 'slot s', 'good'), (440, 'slot s+1', 'neutral'),
                           (630, 'slot s+2', 'bad')):
        body += d._box(x + 3, 62, 184, 42, label, tone, 'normal')
    body += d.line(62, 40, 628, 40, '#17663a') + d.line(62, 34, 62, 46, '#17663a') + d.line(628, 34, 628, 46, '#17663a')
    body += d._text(345, 26, 'codes the master accepts while its own clock is in slot s', '#17663a')
    body += d._text(345, 180, 'master clock: now is inside slot s', size=14) + d.line(345, 165, 345, 130, arrow=True)
    return d.raw('p-slots', 900, 195, body)


def _judge():
    return d.flow('p-judge', {
        'in': (10, 20, 170, 56, 'Identity frame\nheard', 'neutral'),
        'known': (250, 20, 170, 56, 'Device ID\nregistered?', 'pending'),
        'code': (490, 20, 170, 56, 'Code right for\nslot s−1, s or s+1?', 'pending'),
        'new': (720, 20, 170, 56, 'Slot not older than\nthe newest accepted?', 'pending'),
        'drop': (250, 150, 170, 56, 'Ignore,\nstore nothing', 'neutral'),
        'bad': (490, 150, 170, 56, 'Reject: wrong clock\nor invalid alert', 'bad'),
        'ok': (720, 150, 170, 56, 'Count the sighting\nfor presence', 'good'),
    }, [('in', 'known', ''), ('known', 'code', 'yes'), ('code', 'new', 'yes'), ('known', 'drop', 'no'),
        ('code', 'bad', 'no'), ('new', 'ok', 'yes'), ('new', 'bad', 'no')], width=900, height=220)


def _keys():
    return d.flow('p-keys', {
        'mp': (10, 10, 190, 56, 'Master private key\n× phone public key', 'neutral'),
        'z': (270, 10, 150, 56, 'Z\nshared secret', 'pending'),
        's': (10, 110, 190, 56, 'S\nfrom the QR code', 'neutral'),
        'kdf': (270, 110, 150, 56, 'HKDF-SHA256\n64 bytes', 'pending'),
        't': (10, 210, 190, 56, 'T: transcript of\nthe exchange', 'neutral'),
        'adv': (500, 40, 160, 56, 'K_adv\n32 bytes', 'good'),
        'st': (500, 180, 160, 56, 'K_status\n32 bytes', 'good'),
        'a': (720, 40, 170, 56, 'rotating codes', 'neutral'),
        'b': (720, 180, 170, 56, 'status tags\nphone tag\ncheck number', 'neutral'),
    }, [('mp', 'z', ''), ('z', 'kdf', 'input'), ('s', 'kdf', 'salt'), ('t', 'kdf', 'info'),
        ('kdf', 'adv', ''), ('kdf', 'st', ''), ('adv', 'a', ''), ('st', 'b', '')], width=900, height=280)


def _registration():
    return d.sequence('p-registration', ['Phone', 'Master', 'Operator'], [
        (2, 1, 'name of the user'),
        ('note', 1, 'new device ID and S'),
        (1, 2, 'QR code, valid 2 minutes'),
        (2, 0, 'show the code to the camera'),
        ('note', 0, 'new key pair and r\nC = SHA256(PhonePub | r)'),
        (0, 1, 'pairing frame: ID and C[5]'),
        (1, 0, 'connect; read C'),
        (1, 0, 'write MasterPub and master tag'),
        ('note', 0, 'check the tag with S,\nderive the keys'),
        (0, 1, 'read PhonePub, r and phone tag'),
        ('note', 1, 'check C, derive the keys,\ncheck the tag'),
        (1, 2, 'check number'),
        (0, 2, 'check number on the phone'),
        (2, 1, 'Matches'),
        ('note', 1, 'one transaction: new ID active,\nold ID blacklisted'),
        (1, 0, 'signed status: active'),
    ])


def _delivery():
    return d.flow('p-delivery', {
        'change': (10, 20, 180, 56, 'Wanted status differs\nfrom delivered one', 'neutral'),
        'heard': (250, 20, 170, 56, 'Wait for a frame\nwith a valid code', 'pending'),
        'count': (490, 20, 170, 56, 'Raise the counter,\nsave it, sign', 'pending'),
        'write': (720, 20, 170, 56, 'Connect, write,\ndisconnect', 'pending'),
        'done': (720, 160, 170, 56, 'Save as delivered', 'good'),
        'retry': (370, 160, 200, 56, 'Retry after 5, 10, 30 s,\nthen every 10 min', 'bad'),
    }, [('change', 'heard', ''), ('heard', 'count', ''), ('count', 'write', ''), ('write', 'done', 'success'),
        ('write', 'retry', 'failure'), ('retry', 'heard', '')], width=900, height=230)


def _life():
    return d.flow('p-life', {
        'pending': (20, 80, 170, 60, 'Pending\n(QR code shown)', 'pending'),
        'active': (365, 80, 170, 60, 'Active', 'good'),
        'black': (710, 80, 170, 60, 'Blacklisted\n(for ever)', 'bad'),
        'gone': (20, 220, 170, 56, 'Deleted', 'neutral'),
    }, [('pending', 'active', 'Matches'), ('active', 'black', 'Re-register or\nBlock now'),
        ('pending', 'gone', 'time out, cancel,\nDoes not match')], width=900, height=290)


def build(path):
    doc = Paper()
    doc.title('A Rotating-Code Protocol for Proximity Logging over Bluetooth Low Energy',
              'Protocol specification, version 2',
              ['Proximity Logger project · prototype', '30 December 2026'])
    doc.abstract([
        'This paper describes how a phone and a computer identify each other in a small proximity logging '
        'system. A phone announces itself in ordinary Bluetooth Low Energy advertisements, without pairing. '
        'Registration binds the phone to the computer through a one-time secret shown as a QR code, an '
        'elliptic-curve key exchange and a six-digit number compared by a person. Each announcement then '
        'carries a code that changes every fifteen minutes, and each status the computer returns is signed. '
        'The paper gives the wire formats byte by byte, the rules on each side, test vectors, and an '
        'account of what the protocol does not protect against.',
    ], 'Bluetooth Low Energy; advertising; ECDH; HKDF; HMAC; rotating identifiers; proximity')
    doc.contents()

    doc.h(1, 'Introduction', new_page=True)
    doc.p('The system records when registered Android phones come near one computer, the **master**, and '
          'when they leave. The protocol therefore has to let one scanner hear many phones without '
          'connecting to them, make a copied announcement stop working, and let the computer tell a phone '
          'whether it is still registered. It does not need the internet, a server or Bluetooth pairing.')
    doc.p('Version 2 was approved on 30 December 2026 and replaces version 1, which had fixed identifiers '
          'and no authentication. Table 1 summarises the change. Section 4 of the two application '
          'specifications [1, 2] is the normative text; where this paper differs from it, the specification wins.')
    doc.table('Version 1 and version 2 compared.', ['Aspect', 'Version 1', 'Version 2'], [
        ['Identity broadcast', 'Fixed device ID and instance ID', 'Device ID and a code that changes every 15 minutes'],
        ['Registration', 'QR code with an ID', 'QR code with ID and secret, key exchange, check number'],
        ['Status', '2 bytes, unsigned', '14 bytes, counter and HMAC tag'],
        ['Copied broadcast', 'Works for ever', 'Stops after at most 30 or 45 minutes'],
        ['Two phones, one QR code', 'Detected as a conflict', 'Only one can be registered'],
        ['Advertising interval', '250 ms', '1 s'],
    ], [0.24, 0.31, 0.45])

    doc.h(1, 'Overview')
    doc.h(2, 'Roles')
    doc.table('The two parties and their Bluetooth roles.', ['', 'Phone', 'Master (desktop)'], [
        ['Bluetooth role', 'Peripheral: advertiser and GATT server', 'Central: scanner and GATT client'],
        ['Sends', 'Its identity, all the time', 'A status, only when it changes'],
        ['Connects', 'Never starts a connection', 'Briefly, to register or to write a status'],
        ['Holds', 'One device ID and its keys (two during re-registration)', 'All IDs, keys and history'],
    ], [0.2, 0.4, 0.4])
    doc.figure('The exchanges between phone, master and operator. Steps 1 to 5 happen once; 6 and 7 continue.',
               _exchanges())
    doc.h(2, 'Constants and notation')
    doc.table('Protocol constants.', ['Name', 'Value'], [
        ['`FRAME_PREFIX`', '`e707f56e`'],
        ['Frame type: identity, pairing', '`21`, `22`'],
        ['`STATUS_SERVICE_UUID`', '`bd849a75-c99f-4a29-93ce-c2c4a7da3490`'],
        ['`STATUS_CHARACTERISTIC_UUID`', '`08c26f35-1c06-446c-b461-0c3fe8ad2e3c`'],
        ['`PAIR_CHARACTERISTIC_UUID`', '`5a0c4c1e-7d0b-4c55-9d0e-3f1b6a2f8e47`'],
    ], [0.38, 0.62])
    doc.p('`HMAC` means HMAC-SHA256. `[n]` takes the first n bytes and `|` joins byte strings. Quoted text is '
          'ASCII with no terminator. Integers are big-endian. `ID` is the 6 raw bytes of the device ID. A '
          'public key is a P-256 point written as X then Y, 64 bytes, without the `04` prefix.')
    doc.h(2, 'Cryptographic building blocks')
    doc.table('Primitives and their purpose. All are standard and available in both platforms.',
              ['Primitive', 'Used for', 'Reference'], [
                  ['ECDH on curve P-256', 'A shared secret that is never transmitted', '[3, 4]'],
                  ['HKDF-SHA256', 'Turning that secret, `S` and the transcript into two keys', '[5]'],
                  ['HMAC-SHA256', 'Rotating codes, status tags, proof of possession', '[6]'],
                  ['SHA-256', 'The commitment to the phone\u2019s public key', '[7]'],
              ], [0.24, 0.62, 0.14])
    doc.p('Each side must reject a public key that is not a point on the curve, and must compare tags and '
          'codes in constant time, so that the time taken reveals nothing about a partly correct value.')

    doc.h(1, 'The advertisement')
    doc.h(2, 'Why advertising')
    doc.p('A Bluetooth Low Energy device can announce itself in short packets on three advertising channels '
          '(37, 38 and 39) that any listener in range receives without connecting [8]. A master can '
          'therefore watch many phones at once. The phone uses **legacy advertising**, which every Bluetooth '
          'Low Energy computer can receive. Its data field holds 31 bytes, so the whole identity is packed '
          'into one 128-bit service UUID.')
    doc.figure('A legacy advertising packet (above) and its data field (below). The Bluetooth stack builds '
               'everything except the frame. The layout follows the Bluetooth specification; it was not '
               'captured from the air.', _packet())
    doc.p('The advertisement carries no device name, manufacturer data, service data or transmit power, and '
          'not the status service UUID: there is no room for them.')
    doc.h(2, 'Timing and power')
    doc.table('Advertising settings on the phone.', ['Setting', 'Value'], [
        ['Mode', 'Legacy, connectable (and therefore scannable)'],
        ['Interval', '1 second'],
        ['Transmit power', 'Medium'],
        ['Time limit', 'None: the phone advertises in every status'],
    ], [0.3, 0.7])
    doc.p('A scanner does not receive every packet. The master is therefore built to tolerate gaps: its '
          'presence rules average over 30 seconds and declare a departure only after 180 seconds of silence '
          'or weak signal (by default).')

    doc.h(1, 'Frames')
    doc.p('A **frame** is the 16 bytes placed in the advertisement. There are two kinds, told apart by byte 4. '
          'Figures 3 and 4 show them with the values of the test vectors in Section 11.')
    doc.figure('The identity frame, sent by a registered phone.', d.fields('p-identity', [
        (4, 'prefix', 'e7 07 f5 6e', 'neutral'), (1, 'type', '21', 'pending'),
        (6, 'device ID', '7f 3c 9a 52 4b 1e', 'good'), (5, 'rotating code', '18 20 03 fe b6', 'bad')]))
    doc.figure('The pairing frame, sent only while a registration is in progress.', d.fields('p-pairing', [
        (4, 'prefix', 'e7 07 f5 6e', 'neutral'), (1, 'type', '22', 'pending'),
        (6, 'device ID', '7f 3c 9a 52 4b 1e', 'good'), (5, 'commitment C[5]', '6f eb 11 21 07', 'bad')]))
    doc.table('The fields of a frame.', ['Bytes', 'Field', 'Purpose'], [
        ['0 to 3', 'Prefix', 'Picks this system\u2019s frames out of all other advertisements, without connecting'],
        ['4', 'Type', '`21` identity, `22` pairing'],
        ['5 to 10', 'Device ID', '6 random bytes made by the master and carried in the QR code'],
        ['11 to 15', 'Code or commitment', 'Proves possession of the key now, or ties the frame to one exchange'],
    ], [0.13, 0.22, 0.65])
    doc.h(2, 'From bytes to UUID')
    doc.p('Byte 0 is the first pair of hexadecimal digits in the usual text form of the UUID, which groups '
          'the bytes 4, 2, 2, 2 and 6; fields therefore do not line up with the hyphens. The identity frame '
          'above reads `e707f56e-217f-3c9a-524b-1e182003feb6`. On air the sixteen bytes are sent in reverse '
          'order; the operating systems reverse them in both directions, so neither application does. The '
          'result is not a random UUID in the sense of RFC 9562 [9], so its version and variant bits are '
          'never checked.')
    doc.h(2, 'Rotating codes')
    doc.p('Time is divided into slots of 900 seconds. The slot number is the UTC Unix time divided by 900, '
          'rounded down, written as 4 bytes. The code in an identity frame is:')
    doc.code('code = HMAC(K_adv, "proximity/2 adv" | ID | slot)[5]')
    doc.p('The master accepts the code of its current slot and of the slot on either side, which tolerates a '
          'phone clock that is some minutes out. It also remembers the newest slot it has accepted for each '
          'device, in the database, and rejects older ones.')
    doc.figure('Time slots and the window of accepted codes.', _slots())
    doc.p('The phone changes its code at every slot boundary, also while locked, using an Android alarm that '
          'is allowed during idle periods, and recomputes it after a restart or a change of clock. It '
          'replaces the data of the running advertisement and does not stop it.')
    doc.h(2, 'How the master judges a frame')
    doc.figure('The master\u2019s decision for an identity frame.', _judge())
    doc.p('A wrong code never changes presence, status or history. It can only lead to one of two messages:')
    doc.bullets([
        '**Phone clock is wrong**, if the code matches a slot within 24 hours either way, newer than the '
        'newest accepted, and no valid code was heard in the last minute. This search runs at most once a '
        'minute per device.',
        '**Invalid broadcasts using this ID**, if other wrong codes continue for a minute; at most one such '
        'alert every 10 minutes.',
    ])
    doc.p('The three valid codes of each device are cached, so that a normal sighting costs a comparison '
          'and not an HMAC computation.')

    doc.h(1, 'The QR code')
    doc.p('The QR code is the only channel from the master to the phone that does not use the radio. It '
          'holds UTF-8 JSON [10]:')
    doc.code('{"v":2,"id":"7f3c9a524b1e","s":"000102030405060708090a0b0c0d0e0f"}')
    doc.table('Fields of the QR code.', ['Field', 'Content', 'Rule'], [
        ['`v`', 'Protocol version', 'The number 2; a string or any other value is rejected'],
        ['`id`', 'Device ID', 'Exactly 12 lowercase hexadecimal characters'],
        ['`s`', 'Secret `S`, 16 bytes', 'Exactly 32 lowercase hexadecimal characters; used once, never logged'],
    ], [0.1, 0.26, 0.64])
    doc.p('The phone ignores unknown fields. Because `S` is secret, anyone who photographs the code during '
          'its two minutes of validity can attempt to register in the user\u2019s place; the check number '
          'exposes this to the operator.')

    doc.h(1, 'Registration and key establishment')
    doc.p('Registration gives phone and master two shared keys that were never sent over the air. Both sides '
          'make a new P-256 key pair for each attempt; the phone also draws 16 random bytes `r` and commits '
          'to its public key with `C = SHA256(PhonePub | r)` before it sees the master\u2019s key.')
    doc.figure('Registration, from a new user to a registered phone.', _registration())
    doc.h(2, 'Messages')
    doc.table('What is read and written on the pairing characteristic.', ['Step', 'Action', 'Bytes', 'Content'], [
        ['2', 'Master reads', '32', '`C`; its first 5 bytes must match the pairing frame'],
        ['3', 'Master writes', '80', '`MasterPub | HMAC(S, "proximity/2 master" | ID | C | MasterPub)[16]`'],
        ['5', 'Master reads', '96', '`PhonePub | r | HMAC(K_status, "proximity/2 phone" | T)[16]`'],
    ], [0.08, 0.16, 0.09, 0.67])
    doc.p('In step 4 the phone checks the master tag; if it is wrong, it reveals nothing and starts again '
          'with new keys. In step 6 the master checks `C` and then the phone tag; if either is wrong, it '
          'drops that phone and keeps listening. These values are longer than one default Bluetooth packet, '
          'so the phone supports reads at an offset and prepared (long) writes on this characteristic only.')
    doc.h(2, 'Key derivation')
    doc.figure('How the two keys are derived, and what each is used for.', _keys())
    doc.code('Z      = X coordinate of the ECDH result, 32 bytes\n'
             'T      = ID | C | MasterPub | PhonePub | r\n'
             'keys   = HKDF-SHA256(salt = S, input = Z,\n'
             '                     info = "proximity/2 keys" | T, length = 64)\n'
             'K_adv  = keys[0..32]     K_status = keys[32..64]\n'
             'check  = first 8 bytes of HMAC(K_status, "proximity/2 check" | T),\n'
             '         as a number, modulo 1000000, shown as 6 digits')
    doc.h(2, 'The check number')
    doc.p('The operator compares the number on the laptop with the number on the phone and chooses '
          '**Matches** or **Does not match**. Nothing is registered before that choice. The order of the '
          'messages matters: because the phone commits to its key in `C` first, an attacker placed between '
          'the two cannot search for keys that happen to give the same number on both sides. A blind guess '
          'succeeds about once in a million attempts, and each attempt needs a new QR code.')
    doc.h(2, 'Rules of state')
    doc.bullets([
        '**Matches** performs one database transaction: the new device becomes active, the user\u2019s previous '
        'device is blacklisted, and both events are written.',
        '**Does not match**, cancelling, or 2 minutes passing on the master discards the ID, `S` and all keys.',
        'The phone keeps its old ID and keys until it receives a valid signed `active` for the new one.',
        'Before the check number is shown, the phone discards an attempt that is 3 minutes old. After it, the '
        'new keys are saved and no timer discards them; only a later scan that reaches the same point, or the '
        'user, does.',
        'While the phone holds two IDs, it broadcasts the new one if the scan is less than 3 minutes old, if '
        'there is no old ID, or if the old ID has been `replaced`; otherwise the old one.',
        'The phone answers step 3 once per attempt, across all connections.',
    ])

    doc.h(1, 'The status channel')
    doc.h(2, 'GATT layout')
    doc.table('The phone\u2019s only GATT service.', ['Characteristic', 'Properties', 'Value'], [
        ['Status `08c26f35-…`', 'Write with response', '14 bytes'],
        ['Pairing `5a0c4c1e-…`', 'Read, write; long values', '32, 80 and 96 bytes; only while registering'],
    ], [0.34, 0.3, 0.36])
    doc.h(2, 'The status value')
    doc.figure('The 14 bytes the master writes, shown for "active" with counter 1.', d.fields('p-status', [
        (1, 'version', '02', 'neutral'), (1, 'status', '01', 'pending'), (4, 'counter', '00 00 00 01', 'good'),
        (8, 'HMAC tag', '08 74 c2 d8 3a 20 43 09', 'bad')]))
    doc.code('tag = HMAC(K_status, "proximity/2 status" | ID | bytes 0-5)[8]')
    doc.table('Status values.', ['Byte 1', 'Meaning', 'What the phone shows'], [
        ['`01`', 'Active: registered and working', 'Registered'],
        ['`03`', 'Replaced: this ID is blacklisted', 'No longer registered'],
    ], [0.12, 0.48, 0.4])
    doc.p('The value `02` meant "conflict" in version 1 and is no longer used. The master saves the increased '
          'counter **before** each send, including retries, so a number is never used twice. The phone '
          'accepts only a correct tag with a counter higher than the last accepted, which stops a recorded '
          'status from being replayed.')
    doc.table('How the phone answers a write.', ['The phone receives', 'Answer', 'Effect'], [
        ['Correct tag, higher counter', 'Success', 'Saved, then shown'],
        ['Wrong tag or old counter', 'Success', 'Ignored, so that an attacker learns nothing'],
        ['Wrong length', 'Error `0x0D`', 'Rejected'],
        ['Offset other than 0, or a long write', 'Error `0x07` or `0x06`', 'Rejected'],
        ['A status it cannot check or save', 'Error `0x0E`', 'The master tries again'],
    ], [0.4, 0.23, 0.37])
    doc.h(2, 'Delivery')
    doc.figure('Delivery of a status by the master.', _delivery())
    doc.bullets([
        'A status is sent only when it differs from the last delivered one, which is stored; a restart of the '
        'master sends nothing.',
        'Order: a new registration first, then `replaced`, then everything else.',
        'For 10 minutes after **Matches**, the new `active` and the old `replaced` are retried every 30 seconds.',
        'One connection is open at a time: at most 8 seconds of work and 2 to disconnect. A failure never '
        'affects logging.',
    ])

    doc.h(1, 'Implementation methods')
    doc.h(2, 'On the phone (Android, Kotlin)')
    doc.table('Android interfaces used.', ['Task', 'Method'], [
        ['Advertise', '`BluetoothLeAdvertiser.startAdvertisingSet`, legacy mode [11]'],
        ['Change the code', '`AdvertisingSet.setAdvertisingData`, woken by `AlarmManager`'],
        ['Stay alive', 'A foreground service of type `connectedDevice`; restarted after reboot and app update'],
        ['Serve registration and status', '`BluetoothManager.openGattServer`, one primary service'],
        ['Keep keys', 'Android Keystore, as non-exportable HMAC keys [12]; `S` and the key pair only in memory'],
    ], [0.3, 0.7])
    doc.p('After a connection ends, the phone starts a replacement advertisement and stops the old one once '
          'the new one is on air, because a connection ends advertising on some phones. A failed start is '
          'retried after 5, 15, 30 and then every 60 seconds.')
    doc.h(2, 'On the master (Rust)')
    doc.table('Scanning on each operating system.', ['', 'macOS (and Linux)', 'Windows'], [
        ['Method', '`btleplug` scan with an empty filter [13]', '`BluetoothLEAdvertisementWatcher`, passive scanning [14]'],
        ['Why', 'One library for both', 'The library reports a phone\u2019s UUID there only once'],
        ['Sighting', 'One per advertisement event with a signal strength', 'One per received event'],
    ], [0.14, 0.4, 0.46])
    doc.p('No operating system filter is possible, since every phone and every slot gives a different UUID, so '
          'the master checks the prefix itself. It never polls the library\u2019s list of known devices, which '
          'would keep a silent phone "seen". Repeats of one frame within 100 ms count once, a sighting more '
          'than 10 seconds old is ignored, and the protocol code is a module with no input, output or screen '
          'code. Windows and Linux builds have not been tried.')

    doc.h(1, 'Life of a device ID')
    doc.figure('The states a device ID passes through on the master.', _life())
    doc.p('An ID is never issued twice. The keys of a blacklisted device are kept, so that `replaced` can '
          'still be signed for it. A version 1 database is backed up and its live registrations are '
          'blacklisted when version 2 first starts.')

    doc.h(1, 'Security analysis')
    doc.p('The protocol raises the cost of casual imitation. It is **not** strong enough for access control, '
          'unlocking or proof of attendance, and must not be used for them.')
    doc.table('What the protocol checks, and what it cannot.', ['Established', 'Not established'], [
        ['A frame\u2019s code was made with the registered key, for about the present time',
         'That the phone itself transmitted it, here'],
        ['The phone registered is the one whose number the operator compared', 'Who is holding the phone'],
        ['A status came from the master that registered the phone', 'That the phone received it promptly'],
    ], [0.55, 0.45])
    doc.table('Threats and outcomes.', ['Attack', 'Outcome', 'Protected?'], [
        ['Copy a broadcast and repeat it later', 'Works until the code expires: 30 minutes, or 45 if the phone clock is ahead', ('Partly', 'pending')],
        ['Relay a live broadcast to another place', 'The absent user appears present', ('No', 'bad')],
        ['Lend the phone to someone else', 'The history records the phone, not the person', ('No', 'bad')],
        ['Forge a frame for a known ID', 'Rejected; an alert after a minute', ('Yes', 'good')],
        ['Forge or replay a status', 'Acknowledged and ignored', ('Yes', 'good')],
        ['Stand between phone and master at registration', 'The two check numbers differ', ('Yes, if compared', 'pending')],
        ['Follow a phone by its broadcasts', 'The device ID is sent openly and does not change', ('No', 'bad')],
        ['Jam the radio', 'Phones appear to be away', ('No', 'bad')],
        ['Read the master\u2019s database', 'Keys and history are readable; the file is not encrypted', ('No', 'bad')],
    ], [0.34, 0.51, 0.15])
    doc.p('Protecting the computer\u2019s user account and enabling disk encryption are therefore part of using '
          'the system sensibly.')

    doc.h(1, 'Test vectors')
    doc.p('Both applications test every value below, and test that each tag and code is rejected with one bit '
          'changed. The key exchange code behind them was checked against a NIST P-256 vector and an RFC 5869 '
          'vector. The private keys are for tests only.')
    doc.table('Inputs.', ['Name', 'Value'], [
        ['ID', '`7f3c9a524b1e`'],
        ['S', '`000102030405060708090a0b0c0d0e0f`'],
        ['r', '`101112131415161718191a1b1c1d1e1f`'],
        ['phone_priv', '`06c805fb5175e8f9625a037b6667056f01713403c17c4a48147ab6d0bb3d52a8`'],
        ['phone_pub', '`9685ee9bc7268d0bac1ce3551bbaf1bdac035cb1539a4add368051fec595d5040bd67bd1085b843ab42289515cdd43b60104b0b9785e8f169881064f7e443a1e`'],
        ['master_priv', '`9c2dfb8198496c7ef16e55ef6ec7926ae23563d94303f38da4df261b15b5b24c`'],
        ['master_pub', '`564c1894909735f6fe4972b99e484706fb9500b71d87aa4578221c62d1583cbc7939ff64719add8c534a30758e4ce80d6a15843e3509f1585dfd9d276ec28053`'],
    ], [0.18, 0.82])
    doc.table('Derived values and messages.', ['Name', 'Value'], [
        ['commit (C)', '`6feb1121079d701596b8afb618948a1b8407ad4afddc6fb8720d9f78908abdb7`'],
        ['master_tag', '`b708a58bd18f2af25df2c7937633dd05`'],
        ['Z', '`b3c7edcafc740a8dd3dc95a57123da54488c71e72a078956d6af17fecd567df3`'],
        ['K_adv', '`65815eb48a2ac98edd76d662c0e600deb17580f957de878f069c83253f2e53a3`'],
        ['K_status', '`d5a9b0cf2975addbb8d3b2454a552c29d249ded3c068cdf8a8c9212347aa5019`'],
        ['phone_tag', '`c83acd3b997145372b6932e16bf7e38c`'],
        ['Check number', '`687052`'],
        ['Pairing frame', '`e707f56e-227f-3c9a-524b-1e6feb112107`'],
        ['Identity, slot 2000000', '`e707f56e-217f-3c9a-524b-1e182003feb6`'],
        ['Identity, slot 2000001', '`e707f56e-217f-3c9a-524b-1ea1f5e113a9`'],
        ['Active, counter 1', '`0201000000010874c2d83a204309`'],
        ['Replaced, counter 2', '`0203000000022692e21d53dde01a`'],
    ], [0.25, 0.75])

    doc.h(1, 'Changing the protocol')
    doc.p('A change to any UUID, byte position, status value, QR field or advertisement rule needs the '
          'project owner\u2019s approval, a new protocol version and the same edit to both specifications. '
          'Both applications keep the protocol in a module of its own and run the test vectors.')

    doc.references([
        'Proximity Logger project, *Desktop app specification*, version 2.0, 2026 (`desktop-spec.md`), section 4.',
        'Proximity Logger project, *Mobile app specification*, version 2.0, 2026 (`mobile-spec.md`), section 4.',
        'NIST SP 800-56A Rev. 3, *Recommendation for Pair-Wise Key-Establishment Schemes Using Discrete '
        'Logarithm Cryptography*, 2018.',
        'NIST SP 800-186, *Recommendations for Discrete Logarithm-Based Cryptography: Elliptic Curve Domain '
        'Parameters*, 2023.',
        'H. Krawczyk and P. Eronen, RFC 5869, *HMAC-based Extract-and-Expand Key Derivation Function*, 2010.',
        'H. Krawczyk, M. Bellare and R. Canetti, RFC 2104, *HMAC: Keyed-Hashing for Message Authentication*, 1997.',
        'NIST FIPS 180-4, *Secure Hash Standard*, 2015.',
        'Bluetooth SIG, *Bluetooth Core Specification*, version 5.4, 2023.',
        'K. Davis, B. Peabody and P. Leach, RFC 9562, *Universally Unique IDentifiers (UUIDs)*, 2024.',
        'T. Bray, RFC 8259, *The JavaScript Object Notation (JSON) Data Interchange Format*, 2017.',
        'Android Developers, API reference, `android.bluetooth.le.BluetoothLeAdvertiser`.',
        'Android Developers, *Android Keystore system*.',
        '`btleplug`, a cross-platform Bluetooth Low Energy library for Rust, project documentation.',
        'Microsoft Learn, API reference, `BluetoothLEAdvertisementWatcher`.',
    ])
    doc.save(path, 'Proximity Logger · Protocol, version 2')
