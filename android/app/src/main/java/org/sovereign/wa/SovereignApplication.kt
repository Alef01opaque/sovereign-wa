package org.sovereign.wa

import android.app.Application
import android.app.NotificationChannel
import android.app.NotificationManager
import android.os.Build
import org.sovereign.wa.crypto.StrongBoxKeystore
import org.sovereign.wa.service.NativeBridge

class SovereignApplication : Application() {

    override fun onCreate() {
        super.onCreate()

        // 1. Initialize hardware-backed encryption via Pixel Titan M2 StrongBox
        StrongBoxKeystore.initOrGetMasterKey(this)

        // 2. Initialize native Rust core engine
        val dbPath = "${filesDir.absolutePath}/sovereign_wa.db"
        NativeBridge.init(dbPath)

        // 3. Register foreground sync channel
        createNotificationChannel()
    }

    private fun createNotificationChannel() {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val channel = NotificationChannel(
                SYNC_CHANNEL_ID,
                "Sovereign Sync Service",
                NotificationManager.IMPORTANCE_LOW
            ).apply {
                description = "Maintains direct TLS WebSocket connection to WhatsApp gateway"
                setShowBadge(false)
            }
            val manager = getSystemService(NotificationManager::class.java)
            manager.createNotificationChannel(channel)
        }
    }

    companion object {
        const val SYNC_CHANNEL_ID = "sovereign_wa_sync"
    }
}
