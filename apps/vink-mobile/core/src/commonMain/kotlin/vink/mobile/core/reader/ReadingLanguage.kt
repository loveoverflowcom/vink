package vink.mobile.core.reader

/**
 * Supported UI languages for the public reading journey pilot (`#1160`, `#1163`).
 * Independent of an author's work language, URLs and account state.
 */
enum class ReadingLanguage(val code: String, val nativeName: String) {
    Vi("vi", "Tiếng Việt"),
    En("en", "English"),
    ;

    companion object {
        /** Accepts only the exact stored canonical codes `"vi"` and `"en"`. */
        fun parse(raw: String?): ReadingLanguage? = when (raw) {
            "vi" -> Vi
            "en" -> En
            else -> null
        }

        /**
         * Picks the first supported language from an OS-ordered BCP 47 tag list.
         * Never parses raw HTTP `Accept-Language` headers or weights.
         */
        fun resolveDevice(languages: List<String>): ReadingLanguage? {
            for (tag in languages) {
                val parsed = parseBcp47Language(tag)
                if (parsed != null) return parsed
            }
            return null
        }
    }
}

enum class ReadingLanguagePersistence {
    Loaded,
    Unknown,
    Saved,
    Unsaved,
}

enum class ReadingLanguageSource(val id: String) {
    Manual("manual"),
    Device("device"),
    Default("default"),
}

sealed interface ReadingLanguageReadResult {
    data class Ok(val raw: String?) : ReadingLanguageReadResult
    data object Failed : ReadingLanguageReadResult
}

sealed interface ReadingLanguageStoreOp {
    data class Set(val language: ReadingLanguage) : ReadingLanguageStoreOp
    data object Remove : ReadingLanguageStoreOp

    val wireId: String
        get() = when (this) {
            is Set -> "set:${language.code}"
            Remove -> "remove"
        }
}

/**
 * Pure transition result. The runtime applies [state] immediately, then executes [operation]
 * in order and completes it with [writeToken].
 */
data class ReadingLanguageTransition(
    val state: ReadingLanguageState,
    val operation: ReadingLanguageStoreOp? = null,
    val writeToken: Long? = null,
)

/**
 * Pure state machine for reading-language preference (`#1163`, `reading-language-vectors.json`).
 *
 * - Keeps explicit [manual] choice separate from [device] resolution so selecting English while
 *   Automatic already resolves to English still pins `"en"`.
 * - Ignores stale initial reads after an explicit selection and stale write acknowledgements
 *   whose token no longer matches [pendingWriteToken].
 * - Retrying always persists the latest [manual] intent.
 */
data class ReadingLanguageState(
    val manual: ReadingLanguage? = null,
    val device: ReadingLanguage? = null,
    val persistence: ReadingLanguagePersistence = ReadingLanguagePersistence.Loaded,
    val enabled: Boolean = true,
    val readPending: Boolean = false,
    val readTimedOut: Boolean = false,
    val userSelected: Boolean = false,
    val pendingWriteToken: Long? = null,
    private val nextWriteToken: Long = 1L,
) {
    /**
     * True while the pilot is active, initial storage read has not replied, the finite wait
     * has not expired, and the user has not explicitly picked a language in this session.
     * Hosts can render a neutral wait surface so locale-dependent labels do not flash.
     */
    val awaitingInitialRead: Boolean
        get() = enabled && readPending && !readTimedOut && !userSelected

    val automatic: ReadingLanguage
        get() = device ?: ReadingLanguage.Vi

    val effective: ReadingLanguage
        get() = if (!enabled) ReadingLanguage.Vi else manual ?: automatic

    val source: ReadingLanguageSource
        get() = when {
            !enabled -> ReadingLanguageSource.Default
            manual != null -> ReadingLanguageSource.Manual
            device != null -> ReadingLanguageSource.Device
            else -> ReadingLanguageSource.Default
        }

    val isSaving: Boolean
        get() = pendingWriteToken != null

    /** Matches the vector oracle prefix: `off`, `unknown`, `auto`, `vi` or `en`. */
    fun modeId(): String = when {
        !enabled -> "off"
        persistence == ReadingLanguagePersistence.Unknown -> "unknown"
        else -> manual?.code ?: "auto"
    }

    /** Formats `{mode}/{effective}/{source}` for shared vector replay. */
    fun vectorSummary(): String = "${modeId()}/${effective.code}/${source.id}"

    fun select(manual: ReadingLanguage?): ReadingLanguageTransition {
        if (!enabled) return ReadingLanguageTransition(this)
        val token = nextWriteToken
        val op = if (manual != null) ReadingLanguageStoreOp.Set(manual) else ReadingLanguageStoreOp.Remove
        val next = copy(
            manual = manual,
            persistence = if (persistence == ReadingLanguagePersistence.Unsaved) persistence
                else ReadingLanguagePersistence.Loaded,
            readPending = false,
            readTimedOut = false,
            userSelected = true,
            pendingWriteToken = token,
            nextWriteToken = token + 1L,
        )
        return ReadingLanguageTransition(next, operation = op, writeToken = token)
    }

    fun retry(): ReadingLanguageTransition {
        if (!enabled || isSaving || persistence != ReadingLanguagePersistence.Unsaved) {
            return ReadingLanguageTransition(this)
        }
        val token = nextWriteToken
        val op = manual?.let(ReadingLanguageStoreOp::Set) ?: ReadingLanguageStoreOp.Remove
        val next = copy(
            pendingWriteToken = token,
            nextWriteToken = token + 1L,
        )
        return ReadingLanguageTransition(next, operation = op, writeToken = token)
    }

    fun completeWrite(token: Long, succeeded: Boolean): ReadingLanguageState {
        if (pendingWriteToken != token) return this
        return copy(
            persistence = if (succeeded) ReadingLanguagePersistence.Saved else ReadingLanguagePersistence.Unsaved,
            pendingWriteToken = null,
        )
    }

    /** Ends the finite neutral wait without overwriting storage; late reads still apply if unselected. */
    fun timeoutRead(): ReadingLanguageState {
        if (!awaitingInitialRead) return this
        return copy(
            persistence = ReadingLanguagePersistence.Unknown,
            readTimedOut = true,
        )
    }

    fun completeRead(
        result: ReadingLanguageReadResult,
        deviceLanguages: List<String>,
    ): ReadingLanguageState {
        if (!enabled || !readPending || userSelected) return this
        return load(
            stored = result,
            languages = deviceLanguages,
            enabled = true,
            complete = true,
        )
    }

    fun withDeviceLanguages(languages: List<String>): ReadingLanguageState {
        if (!enabled) return this
        return copy(device = ReadingLanguage.resolveDevice(languages))
    }

    companion object {
        fun disabled(): ReadingLanguageState = ReadingLanguageState(
            manual = null,
            device = null,
            persistence = ReadingLanguagePersistence.Loaded,
            enabled = false,
        )

        fun loading(languages: List<String>, enabled: Boolean = true, complete: Boolean = true): ReadingLanguageState {
            if (!enabled || !complete) return disabled()
            return ReadingLanguageState(
                manual = null,
                device = ReadingLanguage.resolveDevice(languages),
                persistence = ReadingLanguagePersistence.Loaded,
                enabled = true,
                readPending = true,
            )
        }

        fun load(
            stored: ReadingLanguageReadResult,
            languages: List<String>,
            enabled: Boolean = true,
            complete: Boolean = true,
        ): ReadingLanguageState {
            if (!enabled || !complete) return disabled()
            val device = ReadingLanguage.resolveDevice(languages)
            return when (stored) {
                is ReadingLanguageReadResult.Failed -> ReadingLanguageState(
                    manual = null,
                    device = device,
                    persistence = ReadingLanguagePersistence.Unknown,
                    enabled = true,
                )
                is ReadingLanguageReadResult.Ok -> ReadingLanguageState(
                    manual = ReadingLanguage.parse(stored.raw),
                    device = device,
                    persistence = ReadingLanguagePersistence.Loaded,
                    enabled = true,
                )
            }
        }
    }
}

/**
 * Validates a BCP 47 language tag (RFC 5646 langtag syntax) using pure Kotlin stdlib and maps
 * supported primary languages (`vi`, `en`) case-insensitively.
 */
internal fun parseBcp47Language(tag: String): ReadingLanguage? {
    if (tag.isEmpty()) return null
    for (ch in tag) {
        if (!isAsciiAlphaNum(ch) && ch != '-') return null
    }
    val parts = tag.split('-')
    if (parts.any { it.isEmpty() }) return null

    var index = 0
    val primary = parts[index++]
    val primaryOk = (primary.length in 2..3 || primary.length in 5..8) && primary.all(::isAsciiLetter)
    if (!primaryOk) return null

    // Optional extlang (up to 3 subtags of 3 ASCII letters) only after a 2-3 letter primary.
    if (primary.length in 2..3) {
        var extCount = 0
        while (index < parts.size && extCount < 3 && parts[index].length == 3 && parts[index].all(::isAsciiLetter)) {
            index++
            extCount++
        }
    }

    // Optional script (4 ASCII letters).
    if (index < parts.size && parts[index].length == 4 && parts[index].all(::isAsciiLetter)) {
        index++
    }

    // Optional region (2 ASCII letters or 3 ASCII digits).
    if (index < parts.size && isRegionSubtag(parts[index])) {
        index++
    }

    // Zero or more variants (5..8 alphanum, or digit + 3 alphanum).
    val variants = mutableSetOf<String>()
    while (index < parts.size && isVariantSubtag(parts[index])) {
        if (!variants.add(parts[index].lowercase())) return null
        index++
    }

    // Zero or more extensions: single non-'x' alphanum followed by one or more 2..8 alphanum subtags.
    val extensions = mutableSetOf<String>()
    while (index < parts.size && isExtensionSingleton(parts[index])) {
        if (!extensions.add(parts[index].lowercase())) return null
        index++
        var extParts = 0
        while (index < parts.size && parts[index].length in 2..8 && parts[index].all(::isAsciiAlphaNum)) {
            index++
            extParts++
        }
        if (extParts == 0) return null
    }

    // Optional privateuse: 'x' followed by one or more 1..8 alphanum subtags.
    if (index < parts.size && parts[index].length == 1 && (parts[index][0] == 'x' || parts[index][0] == 'X')) {
        index++
        var privParts = 0
        while (index < parts.size && parts[index].length in 1..8 && parts[index].all(::isAsciiAlphaNum)) {
            index++
            privParts++
        }
        if (privParts == 0) return null
    }

    if (index != parts.size) return null
    return ReadingLanguage.parse(primary.lowercase())
}

private fun isAsciiLetter(ch: Char): Boolean = ch in 'a'..'z' || ch in 'A'..'Z'
private fun isAsciiDigit(ch: Char): Boolean = ch in '0'..'9'
private fun isAsciiAlphaNum(ch: Char): Boolean = isAsciiLetter(ch) || isAsciiDigit(ch)

private fun isRegionSubtag(subtag: String): Boolean =
    (subtag.length == 2 && subtag.all(::isAsciiLetter)) ||
        (subtag.length == 3 && subtag.all(::isAsciiDigit))

private fun isVariantSubtag(subtag: String): Boolean =
    (subtag.length in 5..8 && subtag.all(::isAsciiAlphaNum)) ||
        (subtag.length == 4 && isAsciiDigit(subtag[0]) && subtag.all(::isAsciiAlphaNum))

private fun isExtensionSingleton(subtag: String): Boolean =
    subtag.length == 1 && isAsciiAlphaNum(subtag[0]) && subtag[0] != 'x' && subtag[0] != 'X'
