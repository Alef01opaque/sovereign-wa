package org.sovereign.wa.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import org.sovereign.wa.ui.theme.*
import org.sovereign.wa.viewmodel.ChatSummary

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ChatListScreen(
    chats: List<ChatSummary>,
    onSelectChat: (String) -> Unit,
    onNewChat: (String) -> Unit
) {
    var showNewChatDialog by remember { mutableStateOf(false) }
    var newJidInput by remember { mutableStateOf("") }

    Scaffold(
        topBar = {
            TopAppBar(
                title = {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = "Sovereign Messaging",
                            fontWeight = FontWeight.Bold,
                            color = SovereignTextPrimary
                        )
                        Spacer(modifier = Modifier.width(8.dp))
                        Icon(
                            imageVector = Icons.Default.Lock,
                            contentDescription = "Hardware Encrypted",
                            tint = SovereignGreen,
                            modifier = Modifier.size(18.dp)
                        )
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(
                    containerColor = SovereignDarkSurface
                )
            )
        },
        floatingActionButton = {
            FloatingActionButton(
                onClick = { showNewChatDialog = true },
                containerColor = SovereignGreen,
                contentColor = Color.Black
            ) {
                Icon(imageVector = Icons.Default.Add, contentDescription = "New Direct Chat")
            }
        },
        containerColor = SovereignDarkBackground
    ) { paddingValues ->
        if (chats.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(paddingValues),
                contentAlignment = Alignment.Center
            ) {
                Text(
                    text = "No active conversations.\nTap + to message any number directly without saving to contacts.",
                    color = SovereignTextSecondary,
                    fontSize = 14.sp,
                    textAlign = androidx.compose.ui.text.style.TextAlign.Center
                )
            }
        } else {
            LazyColumn(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(paddingValues)
            ) {
                items(chats) { chat ->
                    ChatItemRow(chat = chat, onClick = { onSelectChat(chat.jid) })
                    Divider(color = SovereignBorder, thickness = 0.5.dp)
                }
            }
        }

        if (showNewChatDialog) {
            AlertDialog(
                onDismissRequest = { showNewChatDialog = false },
                title = { Text("Direct Message (No Contact Required)") },
                text = {
                    Column {
                        Text(
                            "Enter phone number with international country code (e.g. 15551234567):",
                            fontSize = 13.sp,
                            color = SovereignTextSecondary
                        )
                        Spacer(modifier = Modifier.height(8.dp))
                        OutlinedTextField(
                            value = newJidInput,
                            onValueChange = { newJidInput = it },
                            singleLine = true,
                            colors = OutlinedTextFieldDefaults.colors(
                                focusedBorderColor = SovereignGreen,
                                cursorColor = SovereignGreen
                            )
                        )
                    }
                },
                confirmButton = {
                    TextButton(
                        onClick = {
                            if (newJidInput.isNotBlank()) {
                                val cleanDigits = newJidInput.filter { it.isDigit() }
                                val targetJid = "$cleanDigits@s.whatsapp.net"
                                onNewChat(targetJid)
                                showNewChatDialog = false
                                newJidInput = ""
                            }
                        }
                    ) {
                        Text("Open Chat", color = SovereignGreen)
                    }
                },
                dismissButton = {
                    TextButton(onClick = { showNewChatDialog = false }) {
                        Text("Cancel", color = SovereignTextSecondary)
                    }
                }
            )
        }
    }
}

@Composable
fun ChatItemRow(
    chat: ChatSummary,
    onClick: () -> Unit
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically
    ) {
        Box(
            modifier = Modifier
                .size(48.dp)
                .clip(CircleShape)
                .background(SovereignDarkSurface),
            contentAlignment = Alignment.Center
        ) {
            Text(
                text = chat.name.take(1).uppercase(),
                color = SovereignGreen,
                fontWeight = FontWeight.Bold,
                fontSize = 18.sp
            )
        }

        Spacer(modifier = Modifier.width(16.dp))

        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = chat.name,
                fontWeight = FontWeight.SemiBold,
                color = SovereignTextPrimary,
                fontSize = 16.sp
            )
            Spacer(modifier = Modifier.height(4.dp))
            Text(
                text = chat.lastMessage,
                color = SovereignTextSecondary,
                fontSize = 14.sp,
                maxLines = 1
            )
        }
    }
}
