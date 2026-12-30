package dev.proximity.phone.ui

import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import dev.proximity.phone.service.BroadcastState
import dev.proximity.phone.state.Status

/** What a card's colour says. The title and icon say it too. */
enum class Tone { GOOD, PENDING, DUPLICATE, BAD, NEUTRAL }

fun statusTone(status: Status): Tone = when (status) {
    Status.ACTIVE -> Tone.GOOD
    Status.WAITING -> Tone.PENDING
    Status.CONFLICT -> Tone.DUPLICATE
    Status.REPLACED -> Tone.BAD
    Status.UNREGISTERED -> Tone.NEUTRAL
}

/** Green only while the radio is really advertising. */
fun broadcastTone(state: BroadcastState): Tone = when (state) {
    BroadcastState.ON -> Tone.GOOD
    BroadcastState.STARTING, BroadcastState.RETRYING -> Tone.PENDING
    else -> Tone.BAD
}

/** Background and text colour, for the light and dark themes. */
@Composable
fun Tone.colours(): Pair<Color, Color> {
    val dark = isSystemInDarkTheme()
    val (pale, deep) = when (this) {
        Tone.GOOD -> Color(0xFFC8EFD4) to Color(0xFF0F4D27)
        Tone.PENDING -> Color(0xFFD3E4FF) to Color(0xFF0D3B73)
        Tone.DUPLICATE -> Color(0xFFFFE0A8) to Color(0xFF5C3A00)
        Tone.BAD -> Color(0xFFFFD6D3) to Color(0xFF7D1418)
        Tone.NEUTRAL -> Color(0xFFE2E4E8) to Color(0xFF2E3338)
    }
    return if (dark) deep to pale else pale to deep
}
