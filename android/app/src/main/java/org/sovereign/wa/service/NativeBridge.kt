package org.sovereign.wa.service

object NativeBridge {

    init {
        try {
            System.loadLibrary("wa_core")
        } catch (e: UnsatisfiedLinkError) {
            e.printStackTrace()
        }
    }

    external fun nativeInit(dbPath: String): Boolean
    external fun nativeStartPairing(dbPath: String): Boolean
    external fun nativeStartPairingCode(dbPath: String, phoneNumber: String): Boolean
    external fun nativeInitStore(dbPath: String, keyHex: String): Boolean
    external fun nativeLoadChats(limit: Int): String
    external fun nativeLoadMessages(chatId: String, limit: Int): String
    external fun nativeSendMessage(jid: String, message: String): Boolean
    external fun nativePollEvent(): String
    external fun nativeIsConnected(): Boolean
    external fun nativeDisconnect(): Boolean

    fun init(dbPath: String): Boolean = nativeInit(dbPath)
    fun startPairing(dbPath: String): Boolean = nativeStartPairing(dbPath)
    fun startPairingCode(dbPath: String, phoneNumber: String): Boolean =
        nativeStartPairingCode(dbPath, phoneNumber)
    fun initStore(dbPath: String, keyHex: String): Boolean = nativeInitStore(dbPath, keyHex)
    fun loadChats(limit: Int): String = nativeLoadChats(limit)
    fun loadMessages(chatId: String, limit: Int): String = nativeLoadMessages(chatId, limit)
    fun sendMessage(jid: String, message: String): Boolean = nativeSendMessage(jid, message)
    fun pollEvent(): String = nativePollEvent()
    fun isConnected(): Boolean = nativeIsConnected()
    fun disconnect(): Boolean = nativeDisconnect()
}
