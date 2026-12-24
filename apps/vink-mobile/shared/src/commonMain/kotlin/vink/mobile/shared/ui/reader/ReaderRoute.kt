package vink.mobile.shared.ui.reader

import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Modifier
import vink.mobile.core.reader.PublicAuthorRef
import vink.mobile.core.reader.PublicTag
import vink.mobile.core.reader.ReaderIntent
import vink.mobile.shared.runtime.ReaderRuntime
import vink.ui.LoadingPolicy

/**
 * Shared public Reader route connecting a host-owned [ReaderRuntime] to [ReaderScreen] (`#1182`).
 *
 * Ownership contract (`CHOICE-01 = A`):
 * - The trusted host opens a cold link once via [vink.mobile.shared.runtime.ReaderLinkEntry.open]
 *   (keeping `baseUrl` outside UI parameters), handles `Web` and `Rejected` outcomes before
 *   mounting this composable, and transfers the resulting `Native.runtime` here.
 * - Theme, font scale, and callback updates never recreate the runtime or trigger another read.
 *   Navigation callbacks always invoke the latest lambda supplied by the host.
 * - For warm links, the host calls [vink.mobile.shared.runtime.openLink] on the active [runtime]
 *   once per external event rather than from composition.
 * - Leaving composition or replacing [runtime] (including a new instance for the same work)
 *   stops collecting state, resets [ReaderScreen] via `key(runtime)` so prior content and scroll
 *   never flash, and disposes the old instance once. Do not reuse a disposed [ReaderRuntime];
 *   reopening the same work requires a fresh instance from the host.
 * - [ReaderScreen] stays usable standalone without a [ReaderRuntime].
 */
@Composable
fun ReaderRoute(
    runtime: ReaderRuntime,
    modifier: Modifier = Modifier,
    onBack: (() -> Unit)? = null,
    onOpenHref: ((String) -> Unit)? = null,
    onOpenAuthor: ((PublicAuthorRef) -> Unit)? = null,
    onOpenTag: ((PublicTag) -> Unit)? = null,
    clockMillis: (() -> Long)? = null,
    loadingPolicy: LoadingPolicy = LoadingPolicy(),
    language: ReaderLanguageUi? = null,
) {
    val currentOnBack by rememberUpdatedState(onBack)
    val currentOnOpenHref by rememberUpdatedState(onOpenHref)
    val currentOnOpenAuthor by rememberUpdatedState(onOpenAuthor)
    val currentOnOpenTag by rememberUpdatedState(onOpenTag)

    val hasBack = onBack != null
    val hasOpenHref = onOpenHref != null
    val hasOpenAuthor = onOpenAuthor != null
    val hasOpenTag = onOpenTag != null

    val backCallback: (() -> Unit)? = remember(hasBack) {
        if (hasBack) ({ currentOnBack?.invoke() }) else null
    }
    val openHrefCallback: ((String) -> Unit)? = remember(hasOpenHref) {
        if (hasOpenHref) ({ href -> currentOnOpenHref?.invoke(href) }) else null
    }
    val openAuthorCallback: ((PublicAuthorRef) -> Unit)? = remember(hasOpenAuthor) {
        if (hasOpenAuthor) ({ author -> currentOnOpenAuthor?.invoke(author) }) else null
    }
    val openTagCallback: ((PublicTag) -> Unit)? = remember(hasOpenTag) {
        if (hasOpenTag) ({ tag -> currentOnOpenTag?.invoke(tag) }) else null
    }

    key(runtime) {
        val state by runtime.state.collectAsState()
        val onIntent: (ReaderIntent) -> Unit = remember(runtime) { runtime::dispatch }
        val loadImage: ReaderImageLoad = remember(runtime) { runtime::loadImage }

        DisposableEffect(runtime) {
            onDispose {
                runtime.dispatch(ReaderIntent.Dispose)
            }
        }

        ReaderScreen(
            state = state,
            onIntent = onIntent,
            modifier = modifier,
            onBack = backCallback,
            onOpenHref = openHrefCallback,
            onOpenAuthor = openAuthorCallback,
            onOpenTag = openTagCallback,
            clockMillis = clockMillis,
            loadingPolicy = loadingPolicy,
            language = language,
            loadImage = loadImage,
        )
    }
}
