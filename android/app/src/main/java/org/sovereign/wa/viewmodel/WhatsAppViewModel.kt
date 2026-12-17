package org.sovereign.wa.viewmodel

import android.app.Application
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.os.Build
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import org.json.JSONObject
import org.json.JSONArray
import org.sovereign.wa.crypto.StoreKeyManager
import org.sovereign.wa.service.NativeBridge
import org.sovereign.wa.service.WhatsAppSyncService

data class ChatMessage(
    val id: String,
    val text: String,
    val timestamp: Long,
    val isFromMe: Boolean
)

data class ChatSummary(
    val jid: String,
    val name: String,
    val lastMessage: String,
    val timestamp: Long,
    val unreadCount: Int = 0
)

class WhatsAppViewModel(application: Application) : AndroidViewModel(application) {

    private val _isConnected = MutableStateFlow(false)
    val isConnected: StateFlow<Boolean> = _isConnected.asStateFlow()

    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    private val _qrCode = MutableStateFlow<String?>(null)
    val qrCode: StateFlow<String?> = _qrCode.asStateFlow()

    private val _pairCode = MutableStateFlow<String?>(null)
    val pairCode: StateFlow<String?> = _pairCode.asStateFlow()

    private val _chats = MutableStateFlow<List<ChatSummary>>(emptyList())
    val chats: StateFlow<List<ChatSummary>> = _chats.asStateFlow()

    private val _messages = MutableStateFlow<Map<String, List<ChatMessage>>>(emptyMap())
    val messages: StateFlow<Map<String, List<ChatMessage>>> = _messages.asStateFlow()

    private val eventReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            val json = intent?.getStringExtra(WhatsAppSyncService.EXTRA_EVENT_JSON) ?: return
            handleEventJson(json)
        }
    }

    init {
        val filter = IntentFilter(WhatsAppSyncService.ACTION_WA_EVENT)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            application.registerReceiver(eventReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
        } else {
            application.registerReceiver(eventReceiver, filter)
        }

        // Start background sync service
        val serviceIntent = Intent(application, WhatsAppSyncService::class.java)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            application.startForegroundService(serviceIntent)
        } else {
            application.startService(serviceIntent)
        }

        // Open the encrypted store and (re)connect: if a stored session exists the
        // engine connects without a QR; otherwise it emits one.
        viewModelScope.launch {
            val app = getApplication<Application>()
            val storePath = "${app.filesDir.absolutePath}/sovereign_wa_local.db"
            val keyHex = StoreKeyManager.ensureKey(app)
            if (keyHex == null) {
                _error.value = "Could not unlock local storage. Re-pairing is required."
                return@launch
            }
            if (!NativeBridge.initStore(storePath, keyHex)) {
                _error.value = "Could not open local storage."
                return@launch
            }
            refreshChats()
            val dbPath = "${app.filesDir.absolutePath}/sovereign_wa.db"
            if (!NativeBridge.startPairing(dbPath)) {
                _error.value = "Could not start the engine."
            }
        }
    }

    fun refreshChats() {
        val json = NativeBridge.loadChats(200)
        if (json.isBlank()) return
        val arr = JSONArray(json)
        val list = (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            ChatSummary(
                jid = o.getString("jid"),
                name = o.optString("name", "").ifEmpty { o.getString("jid") },
                lastMessage = "",
                timestamp = o.optLong("last_ts", 0L),
                unreadCount = o.optInt("unread", 0)
            )
        }
        _chats.value = list
    }

    fun loadMessagesFor(jid: String) {
        val json = NativeBridge.loadMessages(jid, 200)
        if (json.isBlank()) return
        val arr = JSONArray(json)
        val list = (0 until arr.length()).map { i ->
            val o = arr.getJSONObject(i)
            ChatMessage(
                id = o.getString("id"),
                text = o.optString("text", ""),
                timestamp = o.optLong("ts", 0L),
                isFromMe = o.optBoolean("is_from_me", false)
            )
        }
        val map = _messages.value.toMutableMap()
        map[jid] = list
        _messages.value = map
    }

    fun clearError() {
        _error.value = null
    }

    fun startPairing() {
        viewModelScope.launch {
            val dbPath = "${getApplication<Application>().filesDir.absolutePath}/sovereign_wa.db"
            NativeBridge.startPairing(dbPath)
        }
    }

    fun startPairingCode(phoneNumber: String) {
        if (phoneNumber.filter { it.isDigit() }.length < 8) return
        viewModelScope.launch {
            val dbPath = "${getApplication<Application>().filesDir.absolutePath}/sovereign_wa.db"
            _pairCode.value = null
            NativeBridge.startPairingCode(dbPath, phoneNumber)
        }
    }

    fun sendMessage(jid: String, text: String) {
        if (text.isBlank()) return
        viewModelScope.launch {
            NativeBridge.sendMessage(jid, text)
            // Optimistically append outgoing message
            val outgoing = ChatMessage(
                id = System.currentTimeMillis().toString(),
                text = text,
                timestamp = System.currentTimeMillis(),
                isFromMe = true
            )
            val currentMap = _messages.value.toMutableMap()
            val list = (currentMap[jid] ?: emptyList()).toMutableList()
            list.add(outgoing)
            currentMap[jid] = list
            _messages.value = currentMap
        }
    }

    private fun handleEventJson(jsonStr: String) {
        try {
            val obj = JSONObject(jsonStr)
            if (obj.has("QrCodeAvailable")) {
                _qrCode.value = obj.getString("QrCodeAvailable")
                _pairCode.value = null
            } else if (obj.has("PairCodeAvailable")) {
                _pairCode.value = obj.getString("PairCodeAvailable")
                _qrCode.value = null
            } else if (obj.has("PairSuccess")) {
                _isConnected.value = true
                _qrCode.value = null
                _pairCode.value = null
                refreshChats()
            } else if (obj.has("ConnectionStateChanged")) {
                val state = obj.getJSONObject("ConnectionStateChanged")
                _isConnected.value = state.getBoolean("is_connected")
            } else if (obj.has("MessageReceived")) {
                val msgObj = obj.getJSONObject("MessageReceived")
                val fromJid = msgObj.getString("from_jid")
                val msg = ChatMessage(
                    id = msgObj.getString("id"),
                    text = msgObj.getString("text"),
                    timestamp = msgObj.getLong("timestamp"),
                    isFromMe = msgObj.getBoolean("is_from_me")
                )
                val currentMap = _messages.value.toMutableMap()
                val list = (currentMap[fromJid] ?: emptyList()).toMutableList()
                list.add(msg)
                currentMap[fromJid] = list
                _messages.value = currentMap

                val chatsList = _chats.value.toMutableList()
                val idx = chatsList.indexOfFirst { it.jid == fromJid }
                val summary = ChatSummary(
                    jid = fromJid,
                    name = fromJid,
                    lastMessage = msg.text,
                    timestamp = msg.timestamp,
                    unreadCount = (chatsList.getOrNull(idx)?.unreadCount ?: 0) + if (msg.isFromMe) 0 else 1
                )
                if (idx >= 0) {
                    chatsList[idx] = summary
                } else {
                    chatsList.add(0, summary)
                }
                _chats.value = chatsList
            } else if (obj.has("LoggedOut")) {
                _isConnected.value = false
                _qrCode.value = null
                _pairCode.value = null
            }
        } catch (e: Exception) {
            e.printStackTrace()
        }
    }

    override fun onCleared() {
        super.onCleared()
        getApplication<Application>().unregisterReceiver(eventReceiver)
    }
}
