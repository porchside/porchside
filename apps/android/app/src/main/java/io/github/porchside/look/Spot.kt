package io.github.porchside.look

import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable

/**
 * Where someone with a remote is on a page. It begins at the first tile, and
 * later where they left it.
 */
class Spot(var last: String?) {
    var isTaken = false
}

val LocalSpot = compositionLocalOf<Spot?> { null }

@Composable
fun rememberSpot(): Spot? = if (isTv) rememberSaveable(saver = Saver({ it.last ?: "" }, { Spot(it.ifEmpty { null }) })) { Spot(null) } else null
