package dev.proximity.phone.ui

import android.annotation.SuppressLint
import android.content.ActivityNotFoundException
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings

/** The system pages this app sends the user to. Each falls back if a phone lacks the first. */

fun Context.openAppSettings() = openFirst(appDetails())

fun Context.openNotificationSettings() = openFirst(
    Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, packageName),
    appDetails(),
)

fun Context.openBluetoothSettings() = openFirst(Intent(Settings.ACTION_BLUETOOTH_SETTINGS))

fun Context.isExemptFromBatteryOptimisation(): Boolean =
    getSystemService(PowerManager::class.java).isIgnoringBatteryOptimizations(packageName)

/** Android's own yes-or-no prompt, or the list of apps if the phone will not show it. */
@SuppressLint("BatteryLife") // Required by section 9: reliable broadcasting depends on it.
fun Context.requestBatteryExemption() = openFirst(
    Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, packageUri()),
    Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS),
    appDetails(),
)

val isSamsung: Boolean = Build.MANUFACTURER.equals("samsung", ignoreCase = true)

/** Samsung's list of apps that never sleep, as documented at developer.samsung.com. */
fun Context.openNeverSleepingApps() = openFirst(
    Intent("com.samsung.android.sm.ACTION_OPEN_CHECKABLE_LISTACTIVITY")
        .setPackage("com.samsung.android.lool")
        .putExtra("activity_type", 2),
    appDetails(),
)

private fun Context.packageUri() = Uri.fromParts("package", packageName, null)

private fun Context.appDetails() = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, packageUri())

private fun Context.openFirst(vararg pages: Intent) {
    for (page in pages) {
        try {
            startActivity(page)
            return
        } catch (_: ActivityNotFoundException) {
            // Try the next one.
        } catch (_: SecurityException) {
            // Some makers restrict their own pages.
        }
    }
}
