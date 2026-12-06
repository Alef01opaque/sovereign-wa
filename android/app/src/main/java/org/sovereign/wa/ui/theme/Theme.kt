package org.sovereign.wa.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable

private val DarkColorScheme = darkColorScheme(
    primary = SovereignGreen,
    background = SovereignDarkBackground,
    surface = SovereignDarkSurface,
    onPrimary = SovereignTextPrimary,
    onBackground = SovereignTextPrimary,
    onSurface = SovereignTextPrimary
)

@Composable
fun SovereignTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = DarkColorScheme,
        content = content
    )
}
