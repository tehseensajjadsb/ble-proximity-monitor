package dev.proximity.phone.ui

/**
 * Android cannot say whether the app is on Samsung's list, so the battery exemption stands for
 * the whole job: once it is given, the step is no longer offered.
 */
fun offersNeverSleeping(samsung: Boolean, batteryOptimised: Boolean): Boolean = samsung && batteryOptimised

/** What the screen offers while a registration is waiting (section 7). */
data class Waiting(
    /** The number to compare with the laptop, if there is one to show. */
    val number: String? = null,
    /** A number was shown, but the app has been closed since and no longer knows it. */
    val numberLost: Boolean = false,
    /** Cancelling drops a registration whose number was shown, which the laptop may have taken. */
    val warnOnCancel: Boolean = false,
)

/** [attempting] means a scan whose key exchange is not finished, which has no number yet. */
fun waitingFor(attempting: Boolean, pending: Boolean, checkNumber: String?): Waiting {
    val shown = pending && !attempting
    return Waiting(checkNumber.takeIf { shown }, shown && checkNumber == null, shown)
}
