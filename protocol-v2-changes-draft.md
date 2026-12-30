# Protocol version 2: two corrections (approved)

Status: **approved by the project owner on 2026-12-30** and copied into both specs, which take precedence. Kept as background.

No message, key, code or test vector changes, so milestone 1 of both apps stays valid.

## A. One answer per attempt

Section 4.5, add to the rules in both specs:

> - The phone answers step 3 once per attempt, across all connections. Any further write is refused and changes nothing.
> - After step 7 the desktop accepts no other phone for that ID.

## B. A confirmed registration must never be lost

**Problem, found by the desktop agent.** On **Matches** the desktop activates the new ID and retires the old one. If the signed `active` does not arrive in time, the phone throws the new keys away and returns to the retired ID. The desktop then says registered, but the phone has to be registered again.

**Fix.** Once the check number has been shown, the phone keeps the new keys. If it has gone back to its old ID, the signed `replaced` for that old ID tells it to use the new one.

### Section 4.5, both specs

Replace the rule that begins "The phone **keeps its old ID and keys**" with:

> - The phone **keeps its old ID and keys** until it receives a valid signed `active` for the new one.
> - Before step 7, a registration that is 3 minutes old is discarded.
> - From step 7 the new ID and keys are saved, and are discarded only when a later scan also reaches step 7, or by the user cancelling. A timer never discards them. A later scan that fails before step 7 leaves them as they were.
> - While both are held, the phone broadcasts the **new** ID if its scan is less than 3 minutes old, or it has no old ID, or its old ID has received a valid signed `replaced`. Otherwise it broadcasts the **old** ID. This is worked out from saved state, so that it survives a restart.

### Section 4.6 delivery, both specs

Replace the rule "After three failures in a row..." with:

> - After three failures in a row, try that phone at most every 10 minutes. Exception: for 10 minutes after **Matches**, retry the new ID's `active` and the old ID's `replaced` every 30 seconds.

### `desktop-spec.md` section 10

Replace "then every 10 minutes" with "then as section 4.6 says".

### `mobile-spec.md` section 7, step 7

Replace with:

> 7. If that has not happened 3 minutes after the scan, it follows section 4.5: it discards an attempt without keys, or keeps the new keys and chooses which ID to broadcast. With no old ID it keeps broadcasting the new one and shows "Not confirmed yet. Keep the phone near the laptop, or scan a new code." The status screen offers **Cancel** while a registration is waiting. Once a check number has been shown, Cancel first warns: "If the laptop already says registered, this phone will have to be registered again."

And add to its rules:

> - If the old ID is `replaced` while new keys are held, keep showing `waiting` for 3 minutes. If no `active` has come by then, show `replaced` and ask for a new code, but keep the new keys.

### Every case

| Case | Result |
|---|---|
| `active` arrives at once | As now |
| `active` is late, no old ID | The phone stays on the new ID until `active` arrives |
| `active` is late, old ID held | The phone returns to the old ID, receives `replaced`, moves to the new ID, receives `active` |
| **Does not match**, cancelled or expired on the desktop, no old ID | The phone cannot be told. After 3 minutes it asks for a new code, and keeps broadcasting an ID the desktop ignores. |
| **Does not match**, cancelled or expired on the desktop, old ID held | The old ID was never retired, so the phone returns to it and works as before |
| Another code is scanned before `active` arrives, and fails before step 7 | The earlier new keys are still held, so the earlier registration can still finish |
| Another code is scanned before `active` arrives, reaches step 7, then **Does not match** | The earlier new keys are gone. The phone must be registered again; accepted, as the operator is there. |
| The user cancels on the phone after **Matches** | The phone must be registered again. The warning says so. |
| The phone restarts while waiting | It carries on from the saved state |
| The old ID is blocked later, with unused new keys held | The phone tries the new ID, gets no answer, and asks for a new code after 3 minutes |

**Limit:** until the phone comes back within range, the desktop shows that user as Away.

**Alternative considered:** the desktop agent suggested that the phone takes turns broadcasting both IDs. It also works, but it halves how often each ID is heard, which matters with 1000 phones.

---

# Further corrections: C and D (approved)

Status: **approved by the project owner on 2026-12-30** and copied into both specs, which take precedence.

No message, key, code or test vector changes. Both are changes for the phone only.

## C. The new ID is retired before the phone hears that it was active

**Problem, found by the phone agent.** After **Matches**, the operator blocks the new ID, or registers the user again, before `active` arrives. The phone then receives a signed `replaced` for an ID it is still waiting on, and no rule says what to do. It waits until the user cancels.

**Fix.** The desktop can only sign for an ID that it activated, so the old ID has been retired as well. Section 4.5, both specs, add:

> - A valid signed `replaced` for the new ID also makes it the current one, with the status `replaced`. The old ID and keys are then deleted.

The phone then shows "No longer registered" and asks for a new code.

## D. The connection drops during the key exchange

**Problem, found in review.** If the link fails after step 3 but before the desktop has read all of step 5, the phone may already count the exchange as done and send identity frames. The desktop is still waiting for a pairing frame, so the registration cannot finish, although its code is still valid.

**Fix.** Section 4.5, both specs, add:

> - The phone reaches step 7 only when the last byte of the step 5 value has been read. If the connection ends before that, it starts again with new keys and a new pairing frame, while the scan is less than 3 minutes old.
> - Scanning the code of the ID that is already pending starts a new attempt for it. The saved keys stay until that attempt reaches step 7.

The second rule covers the case where the very last reply is lost on the way.

---

# Further corrections: E and F (approved)

Status: **approved by the project owner on 2026-12-30** and copied into both specs, which take precedence.

No message, key, code or test vector changes. E is a change for the phone, F for the desktop.

## E. A status that arrives just as the phone changes ID is lost

**Problem, found in review and reproduced in the simulator.** The desktop hears the new ID and connects to send `active`. Before the write arrives, the scan becomes 3 minutes old and the phone goes back to its old ID. The phone checks the status against the old ID only, ignores it, and still acknowledges it. The desktop records it as delivered and never sends it again. The phone then never learns that it is registered.

**Fix.** Section 4.6, both specs, add:

> - While the phone holds two IDs, it checks a status against the keys of both, whichever one it is broadcasting. If neither accepts it and one of the keys could not be used, it answers with error `0x0E`, so that the desktop tries again.

## F. An expired copy is shown as a wrong clock

**Problem, found by the desktop agent and reproduced in review.** When a copied broadcast expires and the real phone is away, the live view shows "Phone clock is wrong" and no alert is written.

**Fix.** Section 4.3, both specs, add to rule 5:

> A code from a slot that is not newer than the newest one accepted for that device is not a wrong clock. Treat it as rule 6 does.

A phone whose clock is set back after registration then gives the "Invalid broadcasts" alert until its clock passes the last accepted slot. A code copied while the desktop could not hear the phone can still look like a wrong clock.
