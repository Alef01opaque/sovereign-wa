package org.sovereign.wa.service

import android.app.Notification
import android.app.Service
import android.content.Intent
import android.os.IBinder
import androidx.core.app.NotificationCompat
import kotlinx.coroutines.*
import org.sovereign.wa.SovereignApplication

class WhatsAppSyncService : Service() {

    private val serviceScope = CoroutineScope(Dispatchers.IO + SupervisorJob())
    private var isRunning = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!isRunning) {
            isRunning = true
            startForeground(SERVICE_NOTIFICATION_ID, createNotification())
            startPollingLoop()
        }
        return START_STICKY
    }

    private fun createNotification(): Notification {
        return NotificationCompat.Builder(this, SovereignApplication.SYNC_CHANNEL_ID)
            .setContentTitle("Sovereign Messaging")
            .setContentText("Direct E2EE connection active (Private Space)")
            .setSmallIcon(android.R.drawable.ic_lock_lock)
            .setOngoing(true)
            .setPriority(NotificationCompat.PRIORITY_MIN)
            .build()
    }

    private fun startPollingLoop() {
        serviceScope.launch {
            while (isActive && isRunning) {
                try {
                    val eventJson = NativeBridge.pollEvent()
                    if (eventJson.isNotBlank()) {
                        // Broadcast event to UI ViewModel
                        val broadcastIntent = Intent(ACTION_WA_EVENT).apply {
                            putExtra(EXTRA_EVENT_JSON, eventJson)
                            setPackage(packageName)
                        }
                        sendBroadcast(broadcastIntent)
                    }
                } catch (e: Exception) {
                    // Prevent crash on transient errors
                }
                delay(200)
            }
        }
    }

    override fun onDestroy() {
        super.onDestroy()
        isRunning = false
        serviceScope.cancel()
    }

    companion object {
        const val SERVICE_NOTIFICATION_ID = 1001
        const val ACTION_WA_EVENT = "org.sovereign.wa.EVENT"
        const val EXTRA_EVENT_JSON = "extra_event_json"
    }
}
