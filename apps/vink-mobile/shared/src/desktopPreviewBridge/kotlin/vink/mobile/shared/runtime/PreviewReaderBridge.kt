package vink.mobile.shared.runtime

import kotlinx.coroutines.CoroutineScope
import vink.mobile.core.WorkId
import vink.mobile.core.reader.ReaderResult
import vink.mobile.shared.data.decodeReader

/**
 * Desktop-only bridge allowing `:preview` to run the real [ReaderRuntime] against original
 * Protobuf contract fixtures through the product [decodeReader] without widening `:shared`'s
 * public API or shipping fixtures/bridge code in product artifacts (`#1183`, `CHOICE-01 = A`).
 */
object PreviewReaderBridge {
    fun decode(expected: WorkId, bytes: ByteArray): ReaderResult = decodeReader(expected, bytes)

    fun openRuntime(
        work: WorkId,
        scope: CoroutineScope,
        read: suspend (WorkId) -> ReaderResult,
        close: () -> Unit = {},
    ): ReaderRuntime = ReaderRuntime(work, scope, read, close)
}
