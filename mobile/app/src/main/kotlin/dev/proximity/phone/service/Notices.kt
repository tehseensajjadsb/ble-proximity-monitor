package dev.proximity.phone.service

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import dev.proximity.phone.R
import dev.proximity.phone.ui.MainActivity

internal const val CHANNEL_ID = "broadcast"
internal const val ALERT_ID = 2

internal fun Context.createChannel() {
    getSystemService(NotificationManager::class.java).createNotificationChannel(
        NotificationChannel(CHANNEL_ID, getString(R.string.channel_name), NotificationManager.IMPORTANCE_LOW),
    )
}

internal fun Context.openApp(): PendingIntent = PendingIntent.getActivity(
    this,
    0,
    Intent(this, MainActivity::class.java),
    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
)

/** An ordinary notification, which outlives the service. Tapping it opens the app. */
internal fun Context.alert(title: Int) {
    createChannel()
    val alert = Notification.Builder(this, CHANNEL_ID)
        .setSmallIcon(R.drawable.ic_warning)
        .setContentTitle(getString(title))
        .setContentIntent(openApp())
        .setAutoCancel(true)
        .build()
    getSystemService(NotificationManager::class.java).notify(ALERT_ID, alert)
}
