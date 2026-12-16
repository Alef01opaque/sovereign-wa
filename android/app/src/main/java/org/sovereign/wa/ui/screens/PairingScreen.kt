package org.sovereign.wa.ui.screens

import android.graphics.Bitmap
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Lock
import androidx.compose.material.icons.filled.QrCode
import androidx.compose.material3.*
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.google.zxing.BarcodeFormat
import com.google.zxing.MultiFormatWriter
import org.sovereign.wa.ui.theme.*

private fun renderQrBitmap(code: String, size: Int = 600): Bitmap? = try {
    val matrix = MultiFormatWriter().encode(code, BarcodeFormat.QR_CODE, size, size)
    val bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888)
    for (x in 0 until size) {
        for (y in 0 until size) {
            bitmap.setPixel(x, y, if (matrix.get(x, y)) android.graphics.Color.BLACK else android.graphics.Color.WHITE)
        }
    }
    bitmap
} catch (e: Exception) {
    null
}

@Composable
fun PairingScreen(
    qrCode: String?,
    onStartPairing: () -> Unit
) {
    Surface(
        modifier = Modifier.fillMaxSize(),
        color = SovereignDarkBackground
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(24.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.Center
        ) {
            Icon(
                imageVector = Icons.Default.Lock,
                contentDescription = "Hardware Security",
                tint = SovereignGreen,
                modifier = Modifier.size(48.dp)
            )

            Spacer(modifier = Modifier.height(16.dp))

            Text(
                text = "Link to Quarantined WhatsApp",
                fontSize = 22.sp,
                fontWeight = FontWeight.Bold,
                color = SovereignTextPrimary
            )

            Spacer(modifier = Modifier.height(8.dp))

            Text(
                text = "1. Open stock WhatsApp in your Quarantine Profile\n2. Go to Settings > Linked Devices\n3. Tap 'Link a device' and scan this screen",
                fontSize = 14.sp,
                color = SovereignTextSecondary,
                textAlign = TextAlign.Center,
                lineHeight = 20.sp
            )

            Spacer(modifier = Modifier.height(32.dp))

            Box(
                modifier = Modifier
                    .size(260.dp)
                    .clip(RoundedCornerShape(16.dp))
                    .background(SovereignDarkSurface)
                    .border(1.dp, SovereignBorder, RoundedCornerShape(16.dp)),
                contentAlignment = Alignment.Center
            ) {
                val qrBitmap = remember(qrCode) { qrCode?.let { renderQrBitmap(it) } }
                if (qrCode != null && qrBitmap != null) {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier.padding(16.dp)
                    ) {
                        Image(
                            bitmap = qrBitmap.asImageBitmap(),
                            contentDescription = "Pairing QR code",
                            modifier = Modifier.size(240.dp)
                        )
                        Spacer(modifier = Modifier.height(8.dp))
                        Text(
                            text = "Scan with Quarantine WhatsApp",
                            fontSize = 12.sp,
                            color = SovereignGreen,
                            fontWeight = FontWeight.Medium
                        )
                    }
                } else {
                    Column(
                        horizontalAlignment = Alignment.CenterHorizontally,
                        modifier = Modifier.padding(16.dp)
                    ) {
                        CircularProgressIndicator(color = SovereignGreen)
                        Spacer(modifier = Modifier.height(16.dp))
                        Text(
                            text = "Awaiting QR generation...",
                            fontSize = 13.sp,
                            color = SovereignTextSecondary
                        )
                    }
                }
            }

            Spacer(modifier = Modifier.height(32.dp))

            Button(
                onClick = onStartPairing,
                colors = ButtonDefaults.buttonColors(containerColor = SovereignGreen),
                shape = RoundedCornerShape(8.dp),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(48.dp)
            ) {
                Text(
                    text = if (qrCode != null) "Refresh Pairing QR" else "Generate Pairing Token",
                    fontSize = 16.sp,
                    fontWeight = FontWeight.SemiBold,
                    color = Color.Black
                )
            }
        }
    }
}
