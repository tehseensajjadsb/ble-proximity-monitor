package dev.proximity.phone.ui

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp

/** The action a screen or warning is asking for: full width and tall. */
@Composable
fun MainButton(text: String, onClick: () -> Unit, enabled: Boolean = true) {
    Button(onClick, Modifier.fillMaxWidth().heightIn(min = 64.dp), enabled = enabled) { Label(text) }
}

/** Any other action on a screen. */
@Composable
fun SecondButton(text: String, onClick: () -> Unit) {
    OutlinedButton(onClick, Modifier.fillMaxWidth().heightIn(min = 56.dp)) { Label(text) }
}

/** Dialog actions sit side by side, so they are tall but not full width. */
@Composable
fun DialogButton(text: String, onClick: () -> Unit) {
    Button(onClick, Modifier.heightIn(min = 56.dp)) { Label(text) }
}

@Composable
fun DialogDismissButton(text: String, onClick: () -> Unit) {
    OutlinedButton(onClick, Modifier.heightIn(min = 56.dp)) { Label(text) }
}

@Composable
private fun Label(text: String) {
    Text(text, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
}
