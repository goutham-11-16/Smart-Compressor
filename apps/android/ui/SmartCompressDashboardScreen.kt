package com.smartcompress.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp

@Composable
fun SmartCompressDashboardScreen(
    onPickVideo: () -> Unit,
    onOpenSettings: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .padding(24.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(
            text = "SmartCompress",
            style = MaterialTheme.typography.headlineMedium,
        )
        Text(
            text = "Make your videos smaller. Keep the moments. Save the storage.",
            style = MaterialTheme.typography.bodyMedium,
        )
        Button(onClick = onPickVideo) {
            Text("Select Video (Gallery / SAF)")
        }
        Button(onClick = onOpenSettings) {
            Text("Preservation Settings")
        }
    }
}
