package dev.proximity.phone.ui

/**
 * Android cannot say whether the app is on Samsung's list, so the battery exemption stands for
 * the whole job: once it is given, the step is no longer offered.
 */
fun offersNeverSleeping(samsung: Boolean, batteryOptimised: Boolean): Boolean = samsung && batteryOptimised
