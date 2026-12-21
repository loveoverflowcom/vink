package vink.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsFocusedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActionScope
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExposedDropdownMenu
import androidx.compose.material3.ExposedDropdownMenuAnchorType
import androidx.compose.material3.ExposedDropdownMenuBox
import androidx.compose.material3.ExposedDropdownMenuDefaults
import androidx.compose.material3.RadioButton
import androidx.compose.material3.RadioButtonDefaults
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldColors
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.key.Key
import androidx.compose.ui.input.key.KeyEventType
import androidx.compose.ui.input.key.key
import androidx.compose.ui.input.key.onPreviewKeyEvent
import androidx.compose.ui.input.key.type
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.error
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.text
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.TextFieldValue
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * Inputs and choices (shared/components.md). Text fields take and return [TextFieldValue] so
 * selection and IME composition survive recomposition — never a String round trip. Values are
 * passed back raw (no trim/normalise/parse). Floating labels use Material's `label` slot. External labels are visible adjacent text,
 * named in the native field semantics (Text, not contentDescription). Both remain present
 * independently of the placeholder. Help and error are adjacent text and
 * `error()` semantics. Validation is the caller's.
 */
enum class FieldMode { Editable, ReadOnly, Disabled }

/** Writing uses the surrounding paper as its fill. Title and body keep their native edit sessions. */
enum class FieldVariant { ExternalLabel, FloatingTonal, Writing }

enum class TextKind(val keyboard: KeyboardType) { Text(KeyboardType.Text), Email(KeyboardType.Email), Url(KeyboardType.Uri), Tel(KeyboardType.Phone) }

data class ChoiceOption(val value: String, val label: String, val disabled: Boolean = false)

private fun String?.present(): String? = this?.takeIf { it.isNotBlank() }

private fun accessibleName(label: String, required: Boolean) = if (required) "$label (bắt buộc)" else label


@Composable
private fun Messages(help: String?, error: String?) {
    if (help != null) VinkText(help, role = TypeRole.Caption, tone = TextTone.Muted)
    if (error != null) {
        Row(horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space1), verticalAlignment = Alignment.Top) {
            VinkIcon(IconName.Error, size = IconSize.Small, tint = LocalVink.current.colors[ColorRole.Error])
            VinkText(error, role = TypeRole.Label, tone = TextTone.Error)
        }
    }
}

/** The native field retains selection/composition. Only its paint changes. */
@Composable
private fun tonalColors(writing: Boolean = false): TextFieldColors {
    val c = LocalVink.current.colors
    val fill = if (writing) Color.Transparent else c[ColorRole.FieldContainer]
    return TextFieldDefaults.colors(
        focusedTextColor = c[ColorRole.OnSurface],
        unfocusedTextColor = c[ColorRole.OnSurface],
        errorTextColor = c[ColorRole.OnSurface],
        focusedContainerColor = fill,
        unfocusedContainerColor = fill,
        errorContainerColor = fill,
        disabledContainerColor = c[ColorRole.DisabledContainer],
        disabledTextColor = c[ColorRole.DisabledContent],
        focusedIndicatorColor = Color.Transparent,
        unfocusedIndicatorColor = Color.Transparent,
        errorIndicatorColor = Color.Transparent,
        disabledIndicatorColor = Color.Transparent,
        cursorColor = c[ColorRole.Primary],
        errorCursorColor = c[ColorRole.Error],
        focusedLabelColor = c[ColorRole.OnSurfaceVariant],
        unfocusedLabelColor = c[ColorRole.OnSurfaceVariant],
        errorLabelColor = c[ColorRole.Error],
        disabledLabelColor = c[ColorRole.DisabledContent],
    )
}

@Composable
private fun Modifier.tonalPerimeter(focused: Boolean, invalid: Boolean, enabled: Boolean, shape: RoundedCornerShape = RoundedCornerShape(VinkDimens.RadiusMd)): Modifier {
    if (!enabled || (!focused && !invalid)) return this
    val c = LocalVink.current.colors
    return border(if (focused) 2.dp else 1.dp, c[if (invalid) ColorRole.Error else ColorRole.FocusRing], shape)
}

private enum class TextControl { Field, Area, Search }

@Composable
private fun TextControlField(
    control: TextControl,
    label: String,
    value: TextFieldValue,
    onValueChange: (TextFieldValue) -> Unit,
    modifier: Modifier,
    help: String?,
    error: String?,
    required: Boolean,
    mode: FieldMode,
    kind: TextKind,
    placeholder: String?,
    minLines: Int,
    onSubmit: ((String) -> Unit)?,
    variant: FieldVariant,
    inputModifier: Modifier,
    imeAction: ImeAction,
    onImeAction: ((ImeAction) -> Unit)?,
    leading: IconName? = null,
) {
    val vink = LocalVink.current
    val c = vink.colors
    val shown = error.present()
    val name = accessibleName(label, required)
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val inputFocus = remember { FocusRequester() }
    val dispatch: KeyboardActionScope.(ImeAction) -> Unit = { action ->
        if (mode == FieldMode.Editable && value.composition == null) {
            when {
                onImeAction != null -> onImeAction(action)
                action == ImeAction.Search && onSubmit != null -> onSubmit(value.text)
                else -> defaultKeyboardAction(action)
            }
        }
    }
    val writing = variant == FieldVariant.Writing
    val shape = RoundedCornerShape(if (control == TextControl.Search) VinkDimens.RadiusFull else VinkDimens.RadiusMd)
    val style = when {
        !writing -> vink.text(VinkTextRoles.Body)
        control == TextControl.Area -> vink.text(VinkTextRoles.Reading)
        else -> {
            val size = VinkDimens.TextDraftTitle.value.sp
            val pageTitle = VinkTextRoles.PageTitle
            vink.text(pageTitle).copy(
                fontFamily = vink.fonts.reading, fontSize = size,
                lineHeight = size * (pageTitle.lineHeight.value / pageTitle.size.value),
            )
        }
    }
    val floating = variant == FieldVariant.FloatingTonal && control != TextControl.Area
    val leadingName = if (control == TextControl.Search) IconName.Search else leading
    val description = help ?: if (mode == FieldMode.Disabled) "Tính năng chưa khả dụng." else null
    Column(modifier, verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1)) {
        if (!floating) Text(
            name,
            (if (writing) Modifier.padding(start = VinkDimens.Space4) else Modifier).clearAndSetSemantics {},
            style = vink.text(VinkTextRoles.Label),
            color = c[if (writing) ColorRole.OnSurfaceVariant else ColorRole.OnSurface],
        )
        TextField(
            value = value,
            onValueChange = onValueChange,
            modifier = inputModifier.focusRequester(inputFocus).fillMaxWidth().heightIn(min = maxOf(48.dp, VinkDimens.DensityControlHeight))
                .tonalPerimeter(focused, shown != null, mode != FieldMode.Disabled, shape)
                .semantics {
                    if (!floating) text = AnnotatedString(name)
                    if (shown != null) error(shown)
                },
            interactionSource = interaction,
            label = if (floating) { { Text(name, style = vink.text(VinkTextRoles.Label)) } } else null,
            enabled = mode != FieldMode.Disabled,
            readOnly = mode == FieldMode.ReadOnly,
            textStyle = style,
            placeholder = placeholder?.let { { Text(it, style = vink.text(VinkTextRoles.Body)) } },
            leadingIcon = leadingName?.let { name -> { VinkIcon(name) } },
            trailingIcon = if (control == TextControl.Search && value.text.isNotEmpty() && mode == FieldMode.Editable) {
                { VinkIconButton(IconName.Close, "Xóa chữ tìm", onPress = {
                    onValueChange(TextFieldValue(""))
                    inputFocus.requestFocus()
                }) }
            } else {
                null
            },
            isError = shown != null,
            keyboardOptions = KeyboardOptions(
                keyboardType = kind.keyboard,
                imeAction = imeAction,
            ),
            keyboardActions = KeyboardActions(
                onNext = { dispatch(ImeAction.Next) }, onPrevious = { dispatch(ImeAction.Previous) },
                onDone = { dispatch(ImeAction.Done) }, onSearch = { dispatch(ImeAction.Search) },
                onGo = { dispatch(ImeAction.Go) }, onSend = { dispatch(ImeAction.Send) },
            ),
            singleLine = control != TextControl.Area && !writing,
            minLines = minLines,
            shape = shape,
            colors = tonalColors(writing),
        )
        Messages(description, shown)
    }
}

@Composable
fun VinkTextField(
    label: String,
    value: TextFieldValue,
    onValueChange: (TextFieldValue) -> Unit,
    modifier: Modifier = Modifier,
    help: String? = null,
    error: String? = null,
    required: Boolean = false,
    mode: FieldMode = FieldMode.Editable,
    kind: TextKind = TextKind.Text,
    placeholder: String? = null,
    variant: FieldVariant = FieldVariant.ExternalLabel,
    inputModifier: Modifier = Modifier,
    imeAction: ImeAction = ImeAction.Next,
    onImeAction: ((ImeAction) -> Unit)? = null,
    leading: IconName? = null,
) = TextControlField(TextControl.Field, label, value, onValueChange, modifier, help, error, required, mode, kind, placeholder, 1, null, variant, inputModifier, imeAction, onImeAction, leading)

/** Multi-line text; newlines, blank lines and leading spaces are kept verbatim. */
@Composable
fun VinkTextArea(
    label: String,
    value: TextFieldValue,
    onValueChange: (TextFieldValue) -> Unit,
    modifier: Modifier = Modifier,
    help: String? = null,
    error: String? = null,
    required: Boolean = false,
    mode: FieldMode = FieldMode.Editable,
    rows: Int = 4,
    placeholder: String? = null,
    inputModifier: Modifier = Modifier,
    imeAction: ImeAction = ImeAction.Default,
    onImeAction: ((ImeAction) -> Unit)? = null,
    variant: FieldVariant = FieldVariant.ExternalLabel,
) = TextControlField(TextControl.Area, label, value, onValueChange, modifier, help, error, required, mode, TextKind.Text, placeholder, rows, null, variant, inputModifier, imeAction, onImeAction)

/** Search input with a clear button while it has text; the IME Search action calls [onSubmit]. */
@Composable
fun VinkSearchField(
    label: String,
    value: TextFieldValue,
    onValueChange: (TextFieldValue) -> Unit,
    modifier: Modifier = Modifier,
    onSubmit: ((String) -> Unit)? = null,
    help: String? = null,
    mode: FieldMode = FieldMode.Editable,
    placeholder: String? = null,
    inputModifier: Modifier = Modifier,
) = TextControlField(TextControl.Search, label, value, onValueChange, modifier, help, null, false, mode, TextKind.Text, placeholder, 1, onSubmit, FieldVariant.FloatingTonal, inputModifier, ImeAction.Search, null)

@Composable
private fun Toggle(
    switch: Boolean,
    label: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    modifier: Modifier,
    help: String?,
    error: String?,
    enabled: Boolean,
) {
    val c = LocalVink.current.colors
    val shown = error.present()
    Column(modifier, verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1)) {
        // Box and label are one toggleable target with one handler.
        Row(
            Modifier.heightIn(min = maxOf(48.dp, VinkDimens.DensityControlHeight))
                .toggleable(checked, enabled = enabled, role = if (switch) Role.Switch else Role.Checkbox, onValueChange = onChange)
                .semantics(mergeDescendants = true) { if (shown != null) error(shown) },
            horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (switch) {
                Switch(
                    checked,
                    onCheckedChange = null,
                    enabled = enabled,
                    colors = SwitchDefaults.colors(checkedTrackColor = c[ColorRole.Primary], checkedThumbColor = c[ColorRole.OnPrimary]),
                )
            } else {
                Checkbox(
                    checked,
                    onCheckedChange = null,
                    enabled = enabled,
                    colors = CheckboxDefaults.colors(
                        checkedColor = c[ColorRole.Primary],
                        uncheckedColor = if (shown != null) c[ColorRole.Error] else c[ColorRole.Outline],
                    ),
                )
            }
            VinkText(label, tone = if (enabled) TextTone.Default else TextTone.Muted)
            if (switch) {
                VinkText(if (checked) "Bật" else "Tắt", Modifier.clearAndSetSemantics {}, TypeRole.Caption, TextTone.Muted)
            }
        }
        Messages(help, shown)
    }
}

@Composable
fun VinkCheckbox(
    label: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    help: String? = null,
    error: String? = null,
    enabled: Boolean = true,
) = Toggle(false, label, checked, onChange, modifier, help, error, enabled)

/** An on/off switch (`Role.Switch`) with a visible Bật/Tắt state. */
@Composable
fun VinkSwitch(
    label: String,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    help: String? = null,
    enabled: Boolean = true,
) = Toggle(true, label, checked, onChange, modifier, help, null, enabled)

/** Visual style of [VinkRadioGroup]: standard radio rows or rounded full-width selection tiles. */
enum class RadioVariant { Standard, Tiles }

/** One of several options in a selectable group; each row or tile is one target. */
@Composable
fun VinkRadioGroup(
    legend: String,
    options: List<ChoiceOption>,
    value: String?,
    onChange: (String) -> Unit,
    modifier: Modifier = Modifier,
    help: String? = null,
    error: String? = null,
    required: Boolean = false,
    enabled: Boolean = true,
    variant: RadioVariant = RadioVariant.Standard,
    groupLabel: String = "",
    selectedFocus: FocusRequester? = null,
    optionStateDescription: ((ChoiceOption) -> String?)? = null,
) {
    val vink = LocalVink.current
    val c = vink.colors
    val shown = error.present()
    val requesters = remember(options.map { it.value }) { List(options.size) { FocusRequester() } }
    fun moveSelection(fromIndex: Int, step: Int): Boolean {
        if (options.isEmpty()) return false
        var idx = fromIndex
        repeat(options.size) {
            idx = (idx + step + options.size) % options.size
            val candidate = options[idx]
            if (enabled && !candidate.disabled) {
                onChange(candidate.value)
                runCatching { requesters[idx].requestFocus() }
                return true
            }
        }
        return false
    }
    Column(modifier, verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1)) {
        if (legend.isNotBlank()) {
            Row(Modifier.semantics(mergeDescendants = true) {}) {
                VinkText(legend, role = TypeRole.Label)
                if (required) VinkText(" (bắt buộc)", role = TypeRole.Caption, tone = TextTone.Muted)
            }
        }
        Column(
            Modifier.selectableGroup().semantics {
                if (groupLabel.isNotBlank()) contentDescription = groupLabel
                if (shown != null) error(shown)
            },
            verticalArrangement = Arrangement.spacedBy(if (variant == RadioVariant.Tiles) 6.dp else 0.dp),
        ) {
            options.forEachIndexed { index, option ->
                val selected = option.value == value
                val on = enabled && !option.disabled
                val hiddenState = optionStateDescription?.invoke(option)?.present()
                val keyNav = if (variant == RadioVariant.Standard) Modifier else Modifier.onPreviewKeyEvent { event ->
                    if (event.type != KeyEventType.KeyDown || !on) {
                        false
                    } else {
                        when (event.key) {
                            Key.DirectionDown, Key.DirectionRight -> moveSelection(index, +1)
                            Key.DirectionUp, Key.DirectionLeft -> moveSelection(index, -1)
                            else -> false
                        }
                    }
                }
                if (variant == RadioVariant.Tiles) {
                    val shape = RoundedCornerShape(16.dp)
                    val containerColor = when {
                        !on -> c[ColorRole.DisabledContainer]
                        selected -> c[ColorRole.Primary]
                        else -> c[ColorRole.SurfaceContainerHighest]
                    }
                    val contentColor = when {
                        !on -> c[ColorRole.DisabledContent]
                        selected -> c[ColorRole.OnPrimary]
                        else -> c[ColorRole.OnSurface]
                    }
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = 56.dp)
                            .clip(shape)
                            .background(containerColor)
                            .focusRequester(requesters[index])
                            .then(if (selected && selectedFocus != null) Modifier.focusRequester(selectedFocus) else Modifier)
                            .then(keyNav)
                            .selectable(selected, enabled = on, role = Role.RadioButton) { onChange(option.value) }
                            .semantics {
                                if (hiddenState != null) stateDescription = hiddenState
                            }
                            .padding(horizontal = VinkDimens.Space4, vertical = VinkDimens.Space2),
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Box(
                            Modifier.size(22.dp).clip(CircleShape)
                                .then(
                                    if (selected) {
                                        Modifier.background(if (on) c[ColorRole.OnPrimary] else c[ColorRole.DisabledContent])
                                    } else {
                                        Modifier.border(
                                            2.dp,
                                            if (shown != null && on) c[ColorRole.Error] else c[ColorRole.Outline],
                                            CircleShape,
                                        )
                                    },
                                ),
                            contentAlignment = Alignment.Center,
                        ) {
                            if (selected) {
                                VinkIcon(
                                    IconName.Check,
                                    Modifier.size(16.dp),
                                    tint = if (on) c[ColorRole.Primary] else c[ColorRole.DisabledContainer],
                                )
                            }
                        }
                        Text(
                            option.label,
                            style = vink.text(VinkTextRoles.Body).copy(fontWeight = vink.text(VinkTextRoles.Section).fontWeight),
                            color = contentColor,
                        )
                    }
                } else {
                    Row(
                        Modifier.fillMaxWidth().heightIn(min = maxOf(48.dp, VinkDimens.DensityControlHeight))
                            .focusRequester(requesters[index])
                            .then(if (selected && selectedFocus != null) Modifier.focusRequester(selectedFocus) else Modifier)
                            .then(keyNav)
                            .selectable(selected, enabled = on, role = Role.RadioButton) { onChange(option.value) }
                            .semantics {
                                if (hiddenState != null) stateDescription = hiddenState
                            },
                        horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space3),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(
                            selected,
                            onClick = null,
                            enabled = on,
                            colors = RadioButtonDefaults.colors(
                                selectedColor = c[ColorRole.Primary],
                                unselectedColor = if (shown != null) c[ColorRole.Error] else c[ColorRole.Outline],
                            ),
                        )
                        VinkText(option.label, tone = if (on) TextTone.Default else TextTone.Muted)
                    }
                }
            }
        }
        Messages(help, shown)
    }
}

/**
 * Material's exposed dropdown (the platform-native menu). Without [required], the first item
 * clears the value (`null`); with it, the placeholder only shows until a value is chosen.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun VinkSelect(
    label: String,
    options: List<ChoiceOption>,
    value: String?,
    onChange: (String?) -> Unit,
    modifier: Modifier = Modifier,
    placeholder: String = "Chọn…",
    help: String? = null,
    error: String? = null,
    required: Boolean = false,
    enabled: Boolean = true,
) {
    val vink = LocalVink.current
    val c = vink.colors
    val shown = error.present()
    var expanded by remember { mutableStateOf(false) }
    val interaction = remember { MutableInteractionSource() }
    val focused by interaction.collectIsFocusedAsState()
    val current = options.firstOrNull { it.value == value }?.label
    Column(modifier, verticalArrangement = Arrangement.spacedBy(VinkDimens.Space1)) {
        ExposedDropdownMenuBox(expanded = expanded, onExpandedChange = { if (enabled) expanded = it }) {
            TextField(
                value = current ?: placeholder,
                onValueChange = {},
                readOnly = true,
                enabled = enabled,
                textStyle = vink.text(VinkTextRoles.Body).copy(color = if (current == null) c[ColorRole.OnSurfaceVariant] else c[ColorRole.OnSurface]),
                trailingIcon = { ExposedDropdownMenuDefaults.TrailingIcon(expanded) },
                isError = shown != null,
                singleLine = true,
                shape = RoundedCornerShape(VinkDimens.RadiusMd),
                colors = tonalColors(),
                interactionSource = interaction,
                label = { Text(accessibleName(label, required)) },
                modifier = Modifier.fillMaxWidth().heightIn(min = maxOf(48.dp, VinkDimens.DensityControlHeight))
                    .tonalPerimeter(focused, shown != null, enabled)
                    .menuAnchor(ExposedDropdownMenuAnchorType.PrimaryNotEditable, enabled)
                    .semantics { if (shown != null) error(shown) },
            )
            ExposedDropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
                if (!required) {
                    DropdownMenuItem(text = { Text(placeholder) }, onClick = {
                        onChange(null)
                        expanded = false
                    })
                }
                options.forEach { option ->
                    DropdownMenuItem(
                        text = { Text(option.label) },
                        enabled = !option.disabled,
                        onClick = {
                            onChange(option.value)
                            expanded = false
                        },
                    )
                }
            }
        }
        Messages(help, shown)
    }
}

/**
 * A caller-built error summary, announced politely-assertively when it appears; each item calls
 * [onSelect] with its field key so the host can move focus (FocusRequester) to that field.
 */
@Composable
fun VinkFormSummary(title: String, items: List<Pair<String, String>>, onSelect: (String) -> Unit, modifier: Modifier = Modifier) {
    if (items.isEmpty()) return
    val c = LocalVink.current.colors
    Column(
        modifier.fillMaxWidth().background(c[ColorRole.ErrorContainer], RoundedCornerShape(VinkDimens.RadiusMd))
            .semantics { liveRegion = LiveRegionMode.Assertive }.padding(VinkDimens.Space4),
        verticalArrangement = Arrangement.spacedBy(VinkDimens.Space2),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(VinkDimens.Space2), verticalAlignment = Alignment.CenterVertically) {
            VinkIcon(IconName.Error, size = IconSize.Small, tint = c[ColorRole.OnErrorContainer])
            Text(title, style = LocalVink.current.text(VinkTextRoles.Label), color = c[ColorRole.OnErrorContainer])
        }
        items.forEach { (field, message) ->
            Text(
                "• $message",
                Modifier.heightIn(min = VinkDimens.SizeHitTarget).clickable(role = Role.Button) { onSelect(field) },
                style = LocalVink.current.text(VinkTextRoles.Body),
                color = c[ColorRole.OnErrorContainer],
                textDecoration = androidx.compose.ui.text.style.TextDecoration.Underline,
            )
        }
    }
}
