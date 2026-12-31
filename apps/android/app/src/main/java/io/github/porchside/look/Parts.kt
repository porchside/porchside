package io.github.porchside.look

import android.content.ClipData
import androidx.annotation.DrawableRes
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.KeyboardActionHandler
import androidx.compose.foundation.text.input.TextFieldLineLimits
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.setTextAndPlaceCursorAtEnd
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.SliderState
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextFieldColors
import androidx.compose.material3.TextFieldLabelScope
import androidx.compose.material3.ripple
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.scale
import androidx.compose.ui.focus.FocusDirection
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusProperties
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.platform.ClipEntry
import androidx.compose.ui.platform.LocalClipboard
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.testTagsAsResourceId
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.compose.ui.window.DialogProperties
import io.github.porchside.R
import io.github.porchside.base.Home
import io.github.porchside.base.quietly
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch

@Composable
fun Sign(@DrawableRes id: Int, name: String? = null, size: Dp = 24.dp, tint: Color = colours.ink) =
    Icon(painterResource(id), name, Modifier.size(size), tint)

@Composable
fun SignButton(@DrawableRes id: Int, name: String, tint: Color = colours.ink, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    IconButton(onClick, Modifier.size(48.dp).ring(isFocused, CircleShape, colours.lamp), interactionSource = source) { Sign(id, name, 22.dp, tint) }
}

@Composable
fun Muted(text: String, modifier: Modifier = Modifier, small: Boolean = false) =
    Text(text, modifier, colours.muted, style = if (small) Words.small else LocalTextStyle.current)

@Composable
fun Heading(text: String, modifier: Modifier = Modifier) = Text(text, modifier.semantics { heading() }, style = Words.section)

/** Something to press, with a card's look, for fingers and remotes. */
@Composable
fun Tile(
    onClick: () -> Unit, modifier: Modifier = Modifier, onHold: (() -> Unit)? = null, enabled: Boolean = true, chosen: Boolean = false,
    plain: Boolean = false, shape: Shape = Space.card, spot: String? = null, content: @Composable ColumnScope.() -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val focus = remember { FocusRequester() }
    val page = LocalSpot.current.takeIf { spot != null && enabled }
    LaunchedEffect(page, spot) {
        if (page == null || page.isTaken || (page.last != null && page.last != spot)) return@LaunchedEffect
        page.isTaken = true
        withFrameNanos {}
        quietly { focus.requestFocus() }
    }
    val watched = if (page == null) Modifier else Modifier.focusRequester(focus).onFocusChanged {
        if (!it.isFocused) return@onFocusChanged
        page.last = spot
        page.isTaken = true
    }
    val isFocused by source.collectIsFocusedAsState()
    val size by animateFloatAsState(if (isFocused && isTv) 1.05f else 1f, label = "focus")
    val line = when {
        isFocused -> BorderStroke(3.dp, colours.lamp)
        chosen -> BorderStroke(2.dp, colours.leaf)
        plain -> null
        else -> BorderStroke(1.dp, colours.hairline)
    }
    Column(
        modifier
            .then(watched)
            .scale(size)
            .clip(shape)
            .background(if (chosen) colours.softLeaf else if (plain) Color.Transparent else colours.surface)
            .then(if (line == null) Modifier else Modifier.border(line, shape))
            .combinedClickable(source, ripple(), enabled, role = Role.Button, onLongClick = onHold, onClick = onClick)
            .semantics { if (chosen) selected = true }
            .alpha(if (enabled) 1f else 0.5f),
        content = content,
    )
}

/** Something that only lies there. */
@Composable
fun Card(modifier: Modifier = Modifier, content: @Composable ColumnScope.() -> Unit) = Column(
    modifier.fillMaxWidth().background(colours.surface, Space.card).border(1.dp, colours.hairline, Space.card).padding(Space.inset),
    Arrangement.spacedBy(10.dp), content = content,
)

/** The one thing to do on a page. */
@Composable
fun MainButton(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    Button(
        onClick, modifier.fillMaxWidth().heightIn(min = 50.dp), enabled, RoundedCornerShape(14.dp), interactionSource = source,
        border = if (isFocused) BorderStroke(3.dp, colours.lamp) else null,
    ) { Text(text, style = Words.card) }
}

@Composable
fun PlainButton(text: String, modifier: Modifier = Modifier, enabled: Boolean = true, @DrawableRes sign: Int? = null, danger: Boolean = false, onClick: () -> Unit) {
    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    TextButton(
        onClick, modifier.heightIn(min = 48.dp), enabled, interactionSource = source, border = if (isFocused) BorderStroke(3.dp, colours.lamp) else null,
    ) {
        val colour = if (danger) colours.danger else colours.leaf
        if (sign != null) Sign(sign, size = 20.dp, tint = colour)
        Text(text, Modifier.padding(start = if (sign == null) 0.dp else 8.dp), colour)
    }
}

/** What went wrong, in words. */
@Composable
fun Problem(text: String) {
    if (text.isEmpty()) return
    Row(
        Modifier.fillMaxWidth().background(colours.softDanger, Space.small).padding(Space.inset).testTag("problem")
            .semantics { liveRegion = LiveRegionMode.Polite },
        Arrangement.spacedBy(10.dp), Alignment.CenterVertically,
    ) {
        Sign(R.drawable.sign_triangle_alert, size = 20.dp, tint = colours.danger)
        Text(text, color = colours.danger)
    }
}

/**
 * Something to type into. With a remote, the keyboard only opens when someone
 * presses OK, because it keeps all other buttons for itself.
 */
@Composable
fun Field(
    label: String, value: String, modifier: Modifier = Modifier, hint: String = "", secret: Boolean = false, tag: String = label,
    type: KeyboardType = KeyboardType.Text, first: Boolean = false, last: Boolean = false, onDone: (() -> Unit)? = null, onChange: (String) -> Unit,
) {
    val focus = LocalFocusManager.current
    val around = remember { FocusRequester() }
    val inside = remember { FocusRequester() }
    var isTyping by remember { mutableStateOf(!isTv) }
    // Not kept when Android ends the app, because it may be a password.
    val typed = remember { TextFieldState(value) }
    var told by remember { mutableStateOf(value) }
    val change by rememberUpdatedState(onChange)
    val tell = {
        val text = typed.text.toString()
        if (text != told) {
            told = text
            change(text)
        }
    }
    LaunchedEffect(typed) { snapshotFlow { typed.text }.collect { tell() } }
    SideEffect {
        // Something else than the person changed it.
        if (value != told) {
            told = value
            typed.setTextAndPlaceCursorAtEnd(value)
        }
    }
    LaunchedEffect(Unit) { if (first) (if (isTv) around else inside).requestFocus() }
    val isLast = last || onDone != null
    val keyboard = KeyboardOptions(
        KeyboardCapitalization.None, autoCorrectEnabled = false, if (secret) KeyboardType.Password else type, if (isLast) ImeAction.Done else ImeAction.Next,
    )
    val enter = KeyboardActionHandler { goOn ->
        tell()
        if (isTv) {
            around.requestFocus()
            if (onDone == null) focus.moveFocus(FocusDirection.Down)
        } else {
            goOn()
        }
        onDone?.invoke()
    }
    val whole = modifier.fillMaxWidth().testTag(tag).onPreviewKeyEvent { event ->
        // The arrows would never leave otherwise.
        val way = when (event.key) {
            Key.DirectionDown -> FocusDirection.Down
            Key.DirectionUp -> FocusDirection.Up
            else -> return@onPreviewKeyEvent false
        }
        if (event.type == KeyEventType.KeyDown) focus.moveFocus(way)
        true
    }
    val field = @Composable { place: Modifier, look: TextFieldColors ->
        val name: @Composable TextFieldLabelScope.() -> Unit = { Text(label) }
        val help: (@Composable () -> Unit)? = if (hint.isEmpty()) null else ({ Text(hint) })
        if (secret) {
            OutlinedSecureTextField(
                typed, place, label = name, supportingText = help, keyboardOptions = keyboard, onKeyboardAction = enter, shape = Space.small, colors = look,
            )
        } else {
            OutlinedTextField(
                typed, place, label = name, supportingText = help, keyboardOptions = keyboard, onKeyboardAction = enter,
                lineLimits = TextFieldLineLimits.SingleLine, shape = Space.small, colors = look,
            )
        }
    }
    if (!isTv) return field(whole.focusRequester(inside), OutlinedTextFieldDefaults.colors())

    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    LaunchedEffect(isTyping) { if (isTyping) inside.requestFocus() }
    Box(whole.focusRequester(around).clickable(source, null) { isTyping = true }) {
        field(
            Modifier.fillMaxWidth().focusRequester(inside).onFocusChanged { if (!it.isFocused) isTyping = false }.focusProperties { canFocus = isTyping },
            if (isFocused) {
                OutlinedTextFieldDefaults.colors(unfocusedBorderColor = colours.lamp, unfocusedContainerColor = colours.softLeaf)
            } else {
                OutlinedTextFieldDefaults.colors()
            },
        )
    }
}

/** Shows how far a film is, and goes to another moment. */
@Composable
fun MomentSlider(share: Float, modifier: Modifier = Modifier, enabled: Boolean = true, onDone: (() -> Unit)? = null, onChange: (Float) -> Unit) {
    val state = remember { SliderState() }
    SideEffect { state.value = share.coerceIn(0f, 1f) }
    Slider(
        state, onChange, modifier.semantics { contentDescription = "Moment" }, enabled, onDone,
        SliderDefaults.colors(thumbColor = colours.lamp, activeTrackColor = colours.lamp, inactiveTrackColor = Color.White.copy(alpha = 0.3f)),
    )
}

@Composable
fun Toggle(text: String, on: Boolean, onChange: (Boolean) -> Unit) {
    val source = remember { MutableInteractionSource() }
    val isFocused by source.collectIsFocusedAsState()
    Row(
        Modifier.fillMaxWidth().ring(isFocused, Space.small, colours.lamp).clip(Space.small)
            .toggleable(on, source, ripple(), role = Role.Switch, onValueChange = onChange)
            .padding(vertical = 6.dp, horizontal = 4.dp),
        Arrangement.spacedBy(12.dp), Alignment.CenterVertically,
    ) {
        Text(text, Modifier.weight(1f))
        Switch(on, null)
    }
}

/** Shows what a remote or a keyboard has chosen. */
fun Modifier.ring(isFocused: Boolean, shape: Shape, colour: Color) = if (isFocused) border(3.dp, colour, shape) else this

/** One of a few. */
@Composable
fun <T> Choose(all: List<Pair<T, String>>, chosen: T, modifier: Modifier = Modifier, onChoose: (T) -> Unit) =
    SingleChoiceSegmentedButtonRow(modifier.fillMaxWidth()) {
        all.forEachIndexed { place, (value, name) ->
            val source = remember { MutableInteractionSource() }
            val isFocused by source.collectIsFocusedAsState()
            val shape = SegmentedButtonDefaults.itemShape(place, all.size)
            SegmentedButton(value == chosen, { onChoose(value) }, shape, Modifier.ring(isFocused, shape, colours.lamp), interactionSource = source) { Text(name, maxLines = 1) }
        }
    }

/** A button that does something, and says what went wrong. */
@Composable
fun WorkButton(home: Home, text: String, busy: String = text, enabled: Boolean = true, work: suspend () -> Unit) {
    var problem by remember { mutableStateOf("") }
    var isBusy by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    Problem(problem)
    MainButton(if (isBusy) busy else text, enabled = enabled && !isBusy) {
        isBusy = true
        problem = ""
        scope.launch {
            try {
                work()
            } catch (error: Exception) {
                if (error is CancellationException) throw error
                problem = home.wordsFor(error)
            }
            isBusy = false
        }
    }
}

/** What just happened, which has to be seen over a form as well. */
val LocalNotes = staticCompositionLocalOf<@Composable () -> Unit> { {} }

/** A form that comes up over a page. */
@OptIn(ExperimentalComposeUiApi::class)
@Composable
fun Paper(title: String, onClose: () -> Unit, content: @Composable ColumnScope.() -> Unit) = Dialog(
    onClose, DialogProperties(usePlatformDefaultWidth = false, decorFitsSystemWindows = false, dismissOnClickOutside = false),
) {
    SeeBars(colours === night)
    Box(Modifier.fillMaxSize().background(colours.ground).semantics { testTagsAsResourceId = true }, Alignment.TopCenter) {
        Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding(), horizontalAlignment = Alignment.CenterHorizontally) {
            val place = if (isTv) Modifier.widthIn(max = 620.dp).padding(14.dp, 26.dp, 14.dp) else Modifier.padding(6.dp)
            Row(place.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                // A remote has its own button for this.
                if (!isTv) SignButton(R.drawable.sign_x, "Close", onClick = onClose)
                Text(title, Modifier.padding(start = 6.dp).semantics { heading() }, style = Words.section, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            Column(
                Modifier.widthIn(max = 620.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(20.dp),
                Arrangement.spacedBy(16.dp), content = content,
            )
        }
        LocalNotes.current()
    }
}

/** Asks before something is gone. */
@Composable
fun Confirm(title: String, text: String, action: String = "Remove", onClose: () -> Unit, onYes: () -> Unit) = AlertDialog(
    onClose,
    confirmButton = {
        PlainButton(action, danger = true) {
            onClose()
            onYes()
        }
    },
    dismissButton = { PlainButton("Cancel", onClick = onClose) },
    title = { Text(title) }, text = { Text(text) },
    containerColor = colours.raised,
)

class Action(val name: String, @param:DrawableRes val sign: Int, val danger: Boolean = false, val run: () -> Unit)

@Composable
fun Menu(actions: List<Action>, open: Boolean, onClose: () -> Unit) = DropdownMenu(open, onClose, containerColor = colours.raised) {
    for (action in actions) {
        val colour = if (action.danger) colours.danger else colours.ink
        DropdownMenuItem(
            { Text(action.name, color = colour) },
            {
                onClose()
                action.run()
            },
            leadingIcon = { Sign(action.sign, size = 20.dp, tint = colour) },
        )
    }
}

@Composable
fun MenuButton(@DrawableRes sign: Int, name: String, actions: List<Action>) = Box {
    var isOpen by remember { mutableStateOf(false) }
    SignButton(sign, name) { isOpen = true }
    Menu(actions, isOpen) { isOpen = false }
}

/** For pages where nothing is yet. */
@Composable
fun Nothing(title: String, text: String, action: String = "", onAction: () -> Unit = {}) = Column(
    Modifier.fillMaxWidth().padding(24.dp), Arrangement.spacedBy(12.dp), Alignment.CenterHorizontally,
) {
    DeviceArt("server", Modifier.widthIn(max = 200.dp), on = false)
    Heading(title)
    Text(text, color = colours.muted, textAlign = TextAlign.Center)
    if (action.isNotEmpty()) MainButton(action, Modifier.widthIn(max = 300.dp), onClick = onAction)
}

/** Something to run on another computer. */
@Composable
fun Command(text: String) = Row(
    Modifier.fillMaxWidth().background(colours.backdrop, Space.small).padding(start = 14.dp, top = 6.dp, bottom = 6.dp),
    verticalAlignment = Alignment.CenterVertically,
) {
    val clipboard = LocalClipboard.current
    val scope = rememberCoroutineScope()
    SelectionContainer(Modifier.weight(1f)) { Text(text, style = Words.code) }
    if (!isTv) {
        SignButton(R.drawable.sign_copy, "Copy") {
            scope.launch { clipboard.setClipEntry(ClipEntry(ClipData.newPlainText("Porchside", text))) }
        }
    }
}
