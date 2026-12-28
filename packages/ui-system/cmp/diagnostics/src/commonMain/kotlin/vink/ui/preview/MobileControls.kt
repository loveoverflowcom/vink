package vink.ui.preview

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.semantics.*
import androidx.compose.ui.text.input.*
import androidx.compose.ui.unit.dp
import vink.ui.*

@Composable
internal fun SampleStatus(text: String) {
    VinkText(text, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, TypeRole.Label)
}

@Composable
internal fun UnderlineField(
    label: String, value: TextFieldValue, change: (TextFieldValue) -> Unit,
    modifier: Modifier = Modifier, icon: IconName? = null, password: Boolean = false,
    errorText: String? = null, search: (() -> Unit)? = null, placeholder: String = label,
) {
    var focused by remember { mutableStateOf(false) }
    var reveal by remember { mutableStateOf(false) }
    val theme = LocalVink.current
    val ink = theme.colors[ColorRole.OnSurface]
    val line = theme.colors[when {
        errorText != null -> ColorRole.Error
        focused -> ColorRole.Primary
        else -> ColorRole.Outline
    }]
    Row(Modifier.fillMaxWidth().heightIn(min = 48.dp).drawBehind {
        val stroke = if (focused || errorText != null) 2.dp.toPx() else 1.dp.toPx()
        val y = size.height - stroke / 2
        drawLine(line, Offset(0f, y), Offset(size.width, y), stroke)
    }, verticalAlignment = Alignment.CenterVertically) {
        if (icon != null) VinkIcon(icon, Modifier.padding(end = 8.dp), size = IconSize.Small)
        BasicTextField(
            value, change, modifier.weight(1f).heightIn(min = 48.dp).onFocusChanged { focused = it.isFocused }
                .semantics {
                    contentDescription = label
                    if (errorText != null) error(errorText)
                },
            textStyle = theme.text(VinkTextRoles.Body).copy(color = ink),
            singleLine = true,
            cursorBrush = SolidColor(theme.colors[ColorRole.Primary]),
            visualTransformation = if (password && !reveal) PasswordVisualTransformation() else VisualTransformation.None,
            keyboardOptions = KeyboardOptions(
                keyboardType = if (password) KeyboardType.Password else if (search != null) KeyboardType.Text else KeyboardType.Email,
                imeAction = if (search != null) ImeAction.Search else if (password) ImeAction.Done else ImeAction.Next,
            ),
            keyboardActions = KeyboardActions(onSearch = { if (value.composition == null) search?.invoke() }),
            decorationBox = { field ->
                Box(contentAlignment = Alignment.CenterStart) {
                    if (search != null && value.text.isEmpty()) VinkText(placeholder, tone = TextTone.Muted)
                    field()
                }
            },
        )
        if (password) VinkIconButton(if (reveal) IconName.VisibilityOff else IconName.VisibilityOutline,
            if (reveal) "Ẩn mật khẩu" else "Hiện mật khẩu", { reveal = !reveal })
        if (search != null && value.text.isNotEmpty()) VinkIconButton(IconName.Close, "Xóa chữ", { change(TextFieldValue()) })
    }
    if (errorText != null) VinkText(errorText, Modifier.semantics { liveRegion = LiveRegionMode.Polite }, TypeRole.Caption, TextTone.Error)
}
