package org.sovereign.wa

import android.os.Bundle
import android.widget.Toast
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.viewModels
import androidx.compose.foundation.layout.Column
import androidx.compose.runtime.*
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import org.sovereign.wa.ui.screens.ChatDetailScreen
import org.sovereign.wa.ui.screens.ChatListScreen
import org.sovereign.wa.ui.screens.PairingScreen
import org.sovereign.wa.ui.theme.SovereignTheme
import org.sovereign.wa.viewmodel.WhatsAppViewModel

class MainActivity : ComponentActivity() {

    private val viewModel: WhatsAppViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        setContent {
            SovereignTheme {
                val isConnected by viewModel.isConnected.collectAsState()
                val qrCode by viewModel.qrCode.collectAsState()
                val pairCode by viewModel.pairCode.collectAsState()
                val chats by viewModel.chats.collectAsState()
                val messagesMap by viewModel.messages.collectAsState()
                val errorMessage by viewModel.error.collectAsState()

                LaunchedEffect(errorMessage) {
                    errorMessage?.let {
                        Toast.makeText(this@MainActivity, it, Toast.LENGTH_LONG).show()
                        viewModel.clearError()
                    }
                }

                var selectedChatJid by remember { mutableStateOf<String?>(null) }

                if (selectedChatJid != null) {
                    val currentJid = selectedChatJid!!
                    val chatMessages = messagesMap[currentJid] ?: emptyList()
                    ChatDetailScreen(
                        jid = currentJid,
                        messages = chatMessages,
                        onSendMessage = { text -> viewModel.sendMessage(currentJid, text) },
                        onBack = { selectedChatJid = null }
                    )
                } else if (chats.isNotEmpty() || isConnected) {
                    Column {
                        if (!isConnected) {
                            Text("Reconnecting…", style = MaterialTheme.typography.bodySmall)
                        }
                        ChatListScreen(
                            chats = chats,
                            onSelectChat = { jid ->
                                viewModel.loadMessagesFor(jid)
                                selectedChatJid = jid
                            },
                            onNewChat = { jid ->
                                viewModel.loadMessagesFor(jid)
                                selectedChatJid = jid
                            }
                        )
                    }
                } else {
                    PairingScreen(
                        qrCode = qrCode,
                        pairCode = pairCode,
                        onStartPairing = { viewModel.startPairing() },
                        onStartPairingCode = { phone -> viewModel.startPairingCode(phone) }
                    )
                }
            }
        }
    }
}
