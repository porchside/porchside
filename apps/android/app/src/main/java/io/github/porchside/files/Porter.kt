package io.github.porchside.files

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import io.github.porchside.MainActivity
import io.github.porchside.R
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.cancel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** Keeps the app alive while files are on their way. */
class Porter : Service() {
    private val scope = MainScope()
    private var last = 0

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        getSystemService(NotificationManager::class.java)
            .createNotificationChannel(NotificationChannel(CHANNEL, getString(R.string.transfers), NotificationManager.IMPORTANCE_LOW))
        val kind = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC else 0
        try {
            ServiceCompat.startForeground(this, 1, notification(), kind)
        } catch (_: IllegalStateException) {
            // The time for today is used up. Files still go while the app is open.
            stopSelf()
        }
        last = startId
        if (waiting.value == 0) stopSelfResult(startId)
        return START_NOT_STICKY
    }

    override fun onCreate() {
        // Goes on if something new began in the meantime.
        scope.launch { waiting.collect { if (it == 0) stopSelfResult(last) } }
    }

    private fun notification(): Notification = NotificationCompat.Builder(this, CHANNEL)
        .setSmallIcon(R.drawable.sign_send)
        .setContentTitle(getString(R.string.sending))
        .setContentIntent(PendingIntent.getActivity(this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE))
        .setProgress(0, 0, true)
        .setOngoing(true)
        .build()

    /** Android only allows this for some hours a day. */
    override fun onTimeout(startId: Int, fgsType: Int) = stopSelf()

    override fun onDestroy() {
        scope.cancel()
    }

    companion object {
        private const val CHANNEL = "transfers"
        private val waiting = MutableStateFlow(0)

        fun begin(context: Context) {
            waiting.update { it + 1 }
            try {
                ContextCompat.startForegroundService(context, Intent(context, Porter::class.java))
            } catch (_: IllegalStateException) {
                // Not allowed right now. Files still go while the app is open.
            }
        }

        fun end() = waiting.update { it - 1 }
    }
}
