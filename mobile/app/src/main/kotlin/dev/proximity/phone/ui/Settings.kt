package dev.proximity.phone.ui

import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.Settings

/** This app's page in the system settings, where a refused permission can be allowed. */
fun Context.openAppSettings() {
    startActivity(
        Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", packageName, null)),
    )
}
