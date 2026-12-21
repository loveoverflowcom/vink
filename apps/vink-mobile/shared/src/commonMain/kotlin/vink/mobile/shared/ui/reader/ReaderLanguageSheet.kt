package vink.mobile.shared.ui.reader

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import vink.mobile.core.reader.ReadingLanguage
import vink.mobile.core.reader.ReadingLanguagePersistence
import vink.mobile.core.reader.ReadingLanguageState
import vink.ui.ButtonVariant
import vink.ui.ChoiceOption
import vink.ui.DialogKind
import vink.ui.DismissPolicy
import vink.ui.RadioVariant
import vink.ui.TextTone
import vink.ui.VinkButton
import vink.ui.VinkDialog
import vink.ui.VinkRadioGroup
import vink.ui.VinkText

/** Immutable snapshot + typed intents connecting the host's language store to [ReaderScreen]. */
data class ReaderLanguageUi(
    val state: ReadingLanguageState,
    val onSelect: (ReadingLanguage?) -> Unit,
    val onRetrySave: () -> Unit,
)

/**
 * Minimal V3 language picker (`#1163`):
 * - L2 B: `VinkDialog(kind = Sheet)` below 600 dp, `Dialog` (max 560 dp) at 600 dp+.
 * - Does not auto-close on selection so arrow-key selection and save errors stay visible.
 * - L3 C error-only: visible copy only when saving fails (`Chưa lưu được` / `Couldn’t save` + Retry).
 * - Scope, storage and Automatic resolution live in `contentDescription` / `stateDescription` /
 *   hidden polite live region.
 */
@Composable
internal fun ReaderLanguageSheet(
    open: Boolean,
    wide: Boolean,
    state: ReadingLanguageState,
    copy: ReaderCopy,
    onSelect: (ReadingLanguage?) -> Unit,
    onRetrySave: () -> Unit,
    onDismiss: () -> Unit,
    returnFocus: FocusRequester,
) {
    val options = listOf(
        ChoiceOption("auto", copy.pickerAuto),
        ChoiceOption(ReadingLanguage.Vi.code, copy.pickerVi),
        ChoiceOption(ReadingLanguage.En.code, copy.pickerEn),
    )
    val selectedValue = state.manual?.code ?: "auto"
    val statusAnnouncement = when (state.persistence) {
        ReadingLanguagePersistence.Saved -> copy.pickerSavedMobile
        ReadingLanguagePersistence.Unknown -> copy.pickerReadError
        ReadingLanguagePersistence.Loaded, ReadingLanguagePersistence.Unsaved -> null
    }

    VinkDialog(
        open = open,
        title = copy.pickerTitle,
        onDismiss = { onDismiss() },
        modifier = Modifier
            .semantics { contentDescription = copy.pickerScopeMobile }
            .testTag("reader-language-dialog"),
        kind = if (wide) DialogKind.Dialog else DialogKind.Sheet,
        dismiss = DismissPolicy.EscapeAndOutside,
        returnFocus = returnFocus,
        content = {
            VinkRadioGroup(
                legend = "",
                options = options,
                value = selectedValue,
                onChange = { value ->
                    onSelect(if (value == "auto") null else ReadingLanguage.parse(value))
                },
                variant = RadioVariant.Tiles,
                optionStateDescription = { option ->
                    if (option.value == "auto") copy.pickerResult(state.automatic) else null
                },
            )
            if (state.persistence == ReadingLanguagePersistence.Unsaved) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .semantics { liveRegion = LiveRegionMode.Assertive }
                        .testTag("reader-language-error"),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    VinkText(copy.pickerSaveError, tone = TextTone.Error)
                    VinkButton(copy.retry, onPress = onRetrySave, variant = ButtonVariant.Text)
                }
            }
            if (statusAnnouncement != null) {
                Box(
                    Modifier
                        .size(1.dp)
                        .semantics {
                            liveRegion = LiveRegionMode.Polite
                            contentDescription = statusAnnouncement
                        }
                        .testTag("reader-language-status"),
                )
            }
        },
        actions = {
            VinkButton(copy.pickerClose, onPress = onDismiss, variant = ButtonVariant.Text)
        },
    )
}
