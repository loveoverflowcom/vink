package vink.mobile.core.reader

import vink.mobile.core.Document
import vink.mobile.core.DocumentFormat
import vink.mobile.core.RevisionId
import vink.mobile.core.WorkId
import vink.mobile.core.testing.PropertyConfig
import vink.mobile.core.testing.PropertyRunner
import vink.mobile.core.testing.PropertyViolation
import java.text.Normalizer
import kotlin.random.Random
import kotlin.test.Test
import kotlin.test.assertTrue

/**
 * Property-based tests for [VinkLinks.parse] and verbatim [Document] source preservation (AC-03, #1197).
 *
 * URL slug invariance (canonical/legacy/changed/NFC/NFD) is verified separately from [Document.source]
 * preservation so slug normalization rules are never conflated with literary manuscript text.
 */
class ReaderLinkPropertyTest {
    private val hexChars = "0123456789abcdef"

    private val vietnameseSlugFragments = listOf(
        "mua-thu-ha-noi",
        "Đêm-ở-Huế",
        "Mùa-mưa-trên-phố-cũ",
        "Bến-sông-trăng-vàng",
        "Tiếng-đàn-bầu-đêm-khuya",
        "Ánh-đèn-phố-nhỏ",
        "Vườn-cũ-rêu-phong",
        "thơ-mới-2026",
    )

    private data class ReaderUrlCase(
        val canonicalUuid: String,
        val rawUuid: String,
        val host: String,
        val port: String,
        val legacyPath: Boolean,
        val slug: String?,
        val trailingSlash: Boolean,
        val queryEntries: List<Pair<String, String>>,
        val fragment: String?,
        val expectedContext: ReaderLinkContext,
    ) {
        fun buildUrl(): String {
            val path = if (legacyPath) {
                "/tac-pham/$rawUuid"
            } else if (slug != null) {
                "/w/$rawUuid/$slug"
            } else {
                "/w/$rawUuid"
            }
            val slash = if (trailingSlash) "/" else ""
            val query = if (queryEntries.isEmpty()) "" else "?" + queryEntries.joinToString("&") { (k, v) -> "$k=$v" }
            val hash = if (fragment != null) "#$fragment" else ""
            return "https://$host$port$path$slash$query$hash"
        }
    }

    private data class WebFallbackCase(
        val url: String,
        val forbiddenSubstrings: List<String>,
        val maxTagCount: Int = 8,
    )

    private data class RejectedUrlCase(
        val category: String,
        val url: String,
        val expectedReason: LinkRejection,
    )

    private data class DocumentSourceCase(
        val formatToken: String,
        val expectedFormat: DocumentFormat,
        val source: String,
        val nfcVariant: String?,
        val nfdVariant: String?,
    )

    private fun randomUuid(rng: Random): String {
        fun hex(n: Int) = buildString(n) { repeat(n) { append(hexChars[rng.nextInt(16)]) } }
        return "${hex(8)}-${hex(4)}-4${hex(3)}-8${hex(3)}-${hex(12)}"
    }

    private fun maybeMixCase(rng: Random, text: String): String = when (rng.nextInt(3)) {
        0 -> text.lowercase()
        1 -> text.uppercase()
        else -> buildString(text.length) {
            for (ch in text) append(if (rng.nextBoolean()) ch.uppercaseChar() else ch.lowercaseChar())
        }
    }

    private fun percentEncodeUtf8(value: String): String = buildString {
        for (b in value.encodeToByteArray()) {
            val u = b.toInt() and 0xFF
            val ch = u.toChar()
            val unreserved = (ch in 'A'..'Z') || (ch in 'a'..'z') || (ch in '0'..'9') ||
                ch == '-' || ch == '_' || ch == '.' || ch == '~'
            if (unreserved) {
                append(ch)
            } else {
                append('%')
                append("0123456789ABCDEF"[u ushr 4])
                append("0123456789ABCDEF"[u and 0x0F])
            }
        }
    }

    private fun generateReaderUrlCase(rng: Random): ReaderUrlCase {
        val uuid = randomUuid(rng)
        val rawUuid = maybeMixCase(rng, uuid)
        val host = maybeMixCase(rng, VinkLinks.CANONICAL_HOST)
        val port = if (rng.nextInt(4) == 0) ":443" else ""
        val legacyPath = rng.nextInt(4) == 0
        val trailingSlash = rng.nextBoolean()

        val slug = if (legacyPath || rng.nextInt(5) == 0) {
            null
        } else {
            val base = vietnameseSlugFragments[rng.nextInt(vietnameseSlugFragments.size)]
            val form = when (rng.nextInt(4)) {
                0 -> Normalizer.normalize(base, Normalizer.Form.NFC)
                1 -> Normalizer.normalize(base, Normalizer.Form.NFD)
                2 -> percentEncodeUtf8(Normalizer.normalize(base, Normalizer.Form.NFC))
                else -> percentEncodeUtf8(Normalizer.normalize(base, Normalizer.Form.NFD))
            }
            form
        }

        val queryEntries = mutableListOf<Pair<String, String>>()
        val commentId = if (rng.nextBoolean()) randomUuid(rng) else null
        if (commentId != null) {
            val key = if (rng.nextBoolean()) "comment" else "nhan-xet"
            queryEntries += key to maybeMixCase(rng, commentId)
        }
        val endorseId = if (rng.nextBoolean()) randomUuid(rng) else null
        if (endorseId != null) {
            val key = if (rng.nextBoolean()) "endorsement-revision" else "ban-tham"
            queryEntries += key to maybeMixCase(rng, endorseId)
        }
        val collectionId = if (rng.nextBoolean()) randomUuid(rng) else null
        if (collectionId != null) {
            val key = if (rng.nextBoolean()) "collection" else "bo-suu-tap"
            queryEntries += key to maybeMixCase(rng, collectionId)
        }
        val cursor = if (rng.nextBoolean()) "cur_${rng.nextInt(1, 999)}" else null
        if (cursor != null) {
            val key = if (rng.nextBoolean()) "collection-cursor" else "trang-bo-suu-tap"
            queryEntries += key to cursor
        }
        // Inject unknown / redirect-like parameters that must be dropped silently.
        if (rng.nextBoolean()) queryEntries += "next" to "https%3A%2F%2Fevil.invalid%2Fphish"
        if (rng.nextBoolean()) queryEntries += "returnTo" to "%2Fdesk"
        if (rng.nextBoolean()) queryEntries += "utm_source" to "share_${rng.nextInt(10)}"

        queryEntries.shuffle(rng)

        val (rawFrag, expectedFrag) = when (rng.nextInt(4)) {
            0 -> null to null
            1 -> "work-endorsement" to "work-endorsement"
            2 -> {
                val fid = randomUuid(rng)
                "comment-${maybeMixCase(rng, fid)}" to "comment-$fid"
            }
            else -> "unknown-section-${rng.nextInt(10)}" to null
        }

        return ReaderUrlCase(
            canonicalUuid = uuid,
            rawUuid = rawUuid,
            host = host,
            port = port,
            legacyPath = legacyPath,
            slug = slug,
            trailingSlash = trailingSlash,
            queryEntries = queryEntries,
            fragment = rawFrag,
            expectedContext = ReaderLinkContext(
                commentId = commentId,
                endorsementRevisionId = endorseId,
                collectionId = collectionId,
                collectionCursor = cursor,
                fragment = expectedFrag,
            ),
        )
    }

    private fun shrinkReaderUrlCase(case: ReaderUrlCase): Sequence<ReaderUrlCase> = sequence {
        if (case.queryEntries.isNotEmpty()) {
            yield(case.copy(queryEntries = emptyList(), expectedContext = case.expectedContext.copy(
                commentId = null,
                endorsementRevisionId = null,
                collectionId = null,
                collectionCursor = null,
            )))
        }
        if (case.fragment != null) {
            yield(case.copy(fragment = null, expectedContext = case.expectedContext.copy(fragment = null)))
        }
        if (case.slug != null) {
            yield(case.copy(slug = null))
        }
        if (case.port.isNotEmpty()) {
            yield(case.copy(port = ""))
        }
        if (case.host != VinkLinks.CANONICAL_HOST) {
            yield(case.copy(host = VinkLinks.CANONICAL_HOST))
        }
        if (case.rawUuid != case.canonicalUuid) {
            yield(case.copy(rawUuid = case.canonicalUuid))
        }
        if (case.trailingSlash) {
            yield(case.copy(trailingSlash = false))
        }
    }

    @Test
    fun canonicalAndLegacyReaderUrlsResolveWorkIdIndependentlyOfSlugAndUnicodeForm() {
        val config = PropertyConfig.resolve(defaultCases = 150, defaultMaxSteps = 6, seedSalt = 0x21L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderLinkPropertyTest.canonicalAndLegacyReaderUrlsResolveWorkIdIndependentlyOfSlugAndUnicodeForm",
            config = config,
            generate = { rng, _ -> generateReaderUrlCase(rng) },
            stepCount = { 6 },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkCandidates(orig, violation, budget, ::shrinkReaderUrlCase, eval)
            },
            format = { c, _ ->
                "url=${PropertyRunner.escapeForDiagnostic(c.buildUrl())}\n" +
                    "expectedWorkId=${c.canonicalUuid}\n" +
                    "expectedContext=${c.expectedContext}"
            },
            evaluate = { c ->
                val rawUrl = c.buildUrl()
                val parsed = VinkLinks.parse(rawUrl)
                val expected = VinkLink.Reader(WorkId(c.canonicalUuid), c.expectedContext)
                if (parsed != expected) {
                    return@check PropertyViolation(
                        firstFailingStep = 1,
                        check = "reader-url-parse",
                        expected = expected.toString(),
                        actual = parsed.toString(),
                        failingSummary = "rawUrl=${PropertyRunner.escapeForDiagnostic(rawUrl)}",
                    )
                }

                // Invariance across omitted slug, changed slug, NFC slug, NFD slug and legacy /tac-pham.
                val queryAndHash = buildString {
                    if (c.queryEntries.isNotEmpty()) {
                        append('?')
                        append(c.queryEntries.joinToString("&") { (k, v) -> "$k=$v" })
                    }
                    if (c.fragment != null) {
                        append('#')
                        append(c.fragment)
                    }
                }
                val nfcSlug = Normalizer.normalize("Đêm-ở-Huế", Normalizer.Form.NFC)
                val nfdSlug = Normalizer.normalize("Đêm-ở-Huế", Normalizer.Form.NFD)
                val equivalents = listOf(
                    "canonical-bare" to "https://vink.forum/w/${c.canonicalUuid}$queryAndHash",
                    "changed-slug" to "https://vink.forum/w/${c.canonicalUuid}/ten-bai-moi-da-doi$queryAndHash",
                    "nfc-slug" to "https://vink.forum/w/${c.canonicalUuid}/$nfcSlug$queryAndHash",
                    "nfd-slug" to "https://vink.forum/w/${c.canonicalUuid}/$nfdSlug$queryAndHash",
                    "legacy-path" to "https://vink.forum/tac-pham/${c.canonicalUuid}$queryAndHash",
                )
                equivalents.forEachIndexed { idx, (label, url) ->
                    val other = VinkLinks.parse(url)
                    if (other != expected) {
                        return@check PropertyViolation(
                            firstFailingStep = idx + 2,
                            check = "reader-url-invariance:$label",
                            expected = expected.toString(),
                            actual = other.toString(),
                            failingSummary = "variantUrl=${PropertyRunner.escapeForDiagnostic(url)}",
                        )
                    }
                }
                null
            },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }

    private fun generateWebFallbackCase(rng: Random): WebFallbackCase {
        val uuid = randomUuid(rng)
        val handle = "tac-gia-${rng.nextInt(1, 500)}"
        val slug = percentEncodeUtf8(
            Normalizer.normalize(
                vietnameseSlugFragments[rng.nextInt(vietnameseSlugFragments.size)],
                if (rng.nextBoolean()) Normalizer.Form.NFC else Normalizer.Form.NFD,
            ),
        )
        val followSuffixes = listOf("followers", "following", "nguoi-theo-doi", "dang-theo-doi")
        val (path, allowDiscovery) = when (rng.nextInt(7)) {
            0 -> "/" to true
            1 -> "/@$handle" to false
            2 -> "/@$handle/${followSuffixes[rng.nextInt(followSuffixes.size)]}" to false
            3 -> (if (rng.nextBoolean()) "/collections/$uuid/$slug" else "/collections/$uuid") to false
            4 -> "/bo-suu-tap/$uuid" to false
            5 -> (if (rng.nextBoolean()) "/tags/$uuid/$slug" else "/tags/$uuid") to true
            else -> "/the/$slug" to true
        }
        val params = mutableListOf<Pair<String, String>>()
        val forbidden = mutableListOf("next=", "returnTo=", "utm_medium=")
        params += "next" to "https%3A%2F%2Fevil.invalid"
        params += "returnTo" to "%2Fme"
        params += "utm_medium" to "email"
        if (allowDiscovery) {
            if (rng.nextBoolean()) params += "q" to percentEncodeUtf8("mưa thu")
            val tagCount = rng.nextInt(0, 11)
            repeat(tagCount) { i -> params += "tag" to "tag-$i" }
            if (rng.nextBoolean()) params += "cursor" to "cur_${rng.nextInt(100)}"
            if (rng.nextBoolean()) params += "mode" to "recent"
        } else {
            if (rng.nextBoolean()) params += "cursor" to "cur_${rng.nextInt(100)}"
            if (rng.nextBoolean()) params += "trang-bo-suu-tap" to "cc_${rng.nextInt(100)}"
        }
        params.shuffle(rng)
        val query = if (params.isEmpty()) "" else "?" + params.joinToString("&") { (k, v) -> "$k=$v" }
        return WebFallbackCase(
            url = "https://${maybeMixCase(rng, VinkLinks.CANONICAL_HOST)}$path$query",
            forbiddenSubstrings = forbidden,
        )
    }

    @Test
    fun publicWebFallbackRoutesSanitizeQueryAndRemainIdempotent() {
        val config = PropertyConfig.resolve(defaultCases = 120, defaultMaxSteps = 2, seedSalt = 0x22L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderLinkPropertyTest.publicWebFallbackRoutesSanitizeQueryAndRemainIdempotent",
            config = config,
            generate = { rng, _ -> generateWebFallbackCase(rng) },
            stepCount = { 2 },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkCandidates(orig, violation, budget, { emptySequence() }, eval)
            },
            format = { c, _ -> "url=${PropertyRunner.escapeForDiagnostic(c.url)}" },
            evaluate = { c ->
                val parsed = VinkLinks.parse(c.url)
                if (parsed !is VinkLink.WebFallback) {
                    return@check PropertyViolation(
                        firstFailingStep = 1,
                        check = "public-web-fallback-classification",
                        expected = "VinkLink.WebFallback",
                        actual = parsed.toString(),
                    )
                }
                if (!parsed.safeWebUrl.startsWith("https://${VinkLinks.CANONICAL_HOST}/")) {
                    return@check PropertyViolation(
                        firstFailingStep = 1,
                        check = "safe-web-origin",
                        expected = "starts with https://vink.forum/",
                        actual = parsed.safeWebUrl,
                    )
                }
                for (bad in c.forbiddenSubstrings) {
                    if (bad in parsed.safeWebUrl) {
                        return@check PropertyViolation(
                            firstFailingStep = 1,
                            check = "disallowed-query-stripped",
                            expected = "no '$bad' in safeWebUrl",
                            actual = parsed.safeWebUrl,
                        )
                    }
                }
                val queryPart = parsed.safeWebUrl.substringAfter('?', "")
                val keptTags = if (queryPart.isEmpty()) 0 else queryPart.split('&').count { it.startsWith("tag=") }
                if (keptTags > c.maxTagCount) {
                    return@check PropertyViolation(
                        firstFailingStep = 1,
                        check = "tag-filter-cap",
                        expected = "tag params <= ${c.maxTagCount}",
                        actual = "tag params = $keptTags (${parsed.safeWebUrl})",
                    )
                }
                // Reparsing safeWebUrl must remain the exact same WebFallback and never loop into Reader.
                val reparsed = VinkLinks.parse(parsed.safeWebUrl)
                if (reparsed != parsed) {
                    return@check PropertyViolation(
                        firstFailingStep = 2,
                        check = "web-fallback-idempotency",
                        expected = parsed.toString(),
                        actual = reparsed.toString(),
                    )
                }
                null
            },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }

    private fun generateRejectedUrlCase(rng: Random): RejectedUrlCase {
        val uuid = randomUuid(rng)
        val otherUuid = randomUuid(rng)
        return when (rng.nextInt(10)) {
            0 -> {
                // Lookalike & non-canonical hosts (subdomain, suffix, trailing dot, percent, Unicode lookalikes).
                val badHosts = listOf(
                    "www.vink.forum",
                    "admin.vink.forum",
                    "vink.forum.evil.com",
                    "evil-vink.forum",
                    "notvink.forum",
                    "vink.forum.",
                    "vink-forum.com",
                    "vınk.forum",
                    "vink.f\u043Erum",
                    "vin\u212A.forum",
                    "vink%2eforum",
                )
                val host = badHosts[rng.nextInt(badHosts.size)]
                RejectedUrlCase("lookalike-host", "https://$host/w/$uuid/slug", LinkRejection.UnsupportedHost)
            }
            1 -> {
                // Encoded slash, backslash, traversal, and double encoding in path.
                val badPaths = listOf(
                    "/w/$uuid%2fextra",
                    "/w/$uuid%2F..%2Fme",
                    "/w/$uuid%5c..",
                    "/w/$uuid%5Cadmin",
                    "/w/$uuid/%252f",
                    "/w/$uuid/%252Fslug",
                    "/w/%252e%252e/$uuid",
                    "/w/$uuid/%255c",
                    "/w/$uuid/..",
                    "/w/$uuid/.",
                    "/w//$uuid",
                    "/w/$uuid/%E0%A4%A",
                    "/w/$uuid/\uD800",
                    "/w/$uuid/%00slug",
                )
                val path = badPaths[rng.nextInt(badPaths.size)]
                RejectedUrlCase("unsafe-path-encoding", "https://vink.forum$path", LinkRejection.UnsafeEncoding)
            }
            2 -> {
                // Double encoding or encoded slash inside allowlisted Reader query parameters.
                val keys = listOf("comment", "nhan-xet", "collection", "bo-suu-tap", "collection-cursor", "trang-bo-suu-tap")
                val badVals = listOf("%252f", "%252F", "%252e", "%2f", "%2F", "%5c", "%00", "%E0%A4%A")
                val k = keys[rng.nextInt(keys.size)]
                val v = badVals[rng.nextInt(badVals.size)]
                RejectedUrlCase("unsafe-reader-query", "https://vink.forum/w/$uuid?$k=$v", LinkRejection.UnsafeEncoding)
            }
            3 -> {
                val badSchemes = listOf(
                    "http://vink.forum/w/$uuid",
                    "vink://vink.forum/w/$uuid",
                    "javascript:alert(1)",
                    "file:///w/$uuid",
                    "http\u017F://vink.forum/w/$uuid",
                    "/w/$uuid",
                    "//vink.forum/w/$uuid",
                )
                RejectedUrlCase("unsupported-scheme", badSchemes[rng.nextInt(badSchemes.size)], LinkRejection.UnsupportedScheme)
            }
            4 -> {
                val badPorts = listOf("80", "8443", "8080", "0443", "")
                val port = badPorts[rng.nextInt(badPorts.size)]
                RejectedUrlCase("unsupported-port", "https://vink.forum:$port/w/$uuid", LinkRejection.UnsupportedPort)
            }
            5 -> {
                val creds = listOf(
                    "https://user:pass@vink.forum/w/$uuid",
                    "https://vink.forum@evil.com/w/$uuid",
                    "https://@vink.forum/w/$uuid",
                )
                RejectedUrlCase("credentials", creds[rng.nextInt(creds.size)], LinkRejection.CredentialsForbidden)
            }
            6 -> {
                val syntaxBad = listOf(
                    "",
                    " https://vink.forum/w/$uuid",
                    "https://vink.forum/w/$uuid ",
                    "https://vink.forum/w/$uuid\n",
                    "https://vink.forum/w/$uuid\r",
                    "https://vink.forum/w/$uuid\\extra",
                    "https://vink.forum/w/$uuid\u0000",
                    "https://vink.forum:443:443/w/$uuid",
                )
                RejectedUrlCase("invalid-syntax", syntaxBad[rng.nextInt(syntaxBad.size)], LinkRejection.InvalidSyntax)
            }
            7 -> {
                // Invalid WorkId: slug used as WorkId, truncated id, percent-encoded hex.
                val badIds = listOf(
                    "/w/mau-mua-tren-pho-cu",
                    "/w/12345",
                    "/w/%${uuid[0].code.toString(16)}${uuid.drop(1)}",
                    "/tac-pham/ten-bai-viet",
                    "/tac-pham/${uuid.dropLast(1)}z",
                )
                RejectedUrlCase("invalid-work-id", "https://vink.forum${badIds[rng.nextInt(badIds.size)]}", LinkRejection.InvalidWorkId)
            }
            8 -> {
                // Forbidden private, staff, API, and system routes.
                val forbiddenPaths = listOf(
                    "/me",
                    "/toi",
                    "/settings/privacy",
                    "/desk/$uuid",
                    "/ban-viet/$uuid",
                    "/notifications",
                    "/thong-bao",
                    "/members",
                    "/thanh-vien",
                    "/moderation/cases/$uuid",
                    "/kiem-duyet",
                    "/feedback",
                    "/phan-hoi",
                    "/system/analytics",
                    "/he-thong",
                    "/admin",
                    "/api/v1/works/$uuid/reader",
                    "/health/ready",
                    "/pkg/vink.js",
                    "/.well-known/assetlinks.json",
                    "/sitemap.xml",
                    "/sitemap-works-1.xml",
                    "/tac-pham/$uuid/tham/$otherUuid",
                    "/@an-nhien/da-luu",
                    "/?mode=following",
                )
                RejectedUrlCase("forbidden-path", "https://vink.forum${forbiddenPaths[rng.nextInt(forbiddenPaths.size)]}", LinkRejection.ForbiddenPath)
            }
            else -> {
                // Encoded static prefix or unsupported path arity.
                val unsupportedPaths = listOf(
                    "/%77/$uuid",
                    "/tac%2Dpham/$uuid",
                    "/W/$uuid",
                    "/w",
                    "/w/$uuid/slug/extra",
                    "/tac-pham",
                    "/tac-pham/$uuid/extra",
                    "/explore",
                    "/login",
                    "/@admin",
                    "/@vink",
                )
                RejectedUrlCase("unsupported-path", "https://vink.forum${unsupportedPaths[rng.nextInt(unsupportedPaths.size)]}", LinkRejection.UnsupportedPath)
            }
        }
    }

    @Test
    fun forbiddenHostsEncodingsAndPrivateRoutesAreAlwaysRejected() {
        val config = PropertyConfig.resolve(defaultCases = 200, defaultMaxSteps = 1, seedSalt = 0x23L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderLinkPropertyTest.forbiddenHostsEncodingsAndPrivateRoutesAreAlwaysRejected",
            config = config,
            generate = { rng, _ -> generateRejectedUrlCase(rng) },
            stepCount = { 1 },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkCandidates(orig, violation, budget, { emptySequence() }, eval)
            },
            format = { c, _ ->
                "category=${c.category}\nurl=${PropertyRunner.escapeForDiagnostic(c.url)}\nexpectedReason=${c.expectedReason}"
            },
            evaluate = { c ->
                val actual = VinkLinks.parse(c.url)
                val expected = VinkLink.Rejected(c.expectedReason)
                if (actual != expected) {
                    PropertyViolation(
                        firstFailingStep = 1,
                        check = "rejected-url:${c.category}",
                        expected = expected.toString(),
                        actual = actual.toString(),
                    )
                } else {
                    null
                }
            },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }

    private fun generateDocumentSourceCase(rng: Random): DocumentSourceCase {
        val (token, expectedFormat) = if (rng.nextBoolean()) {
            "default" to DocumentFormat.LegacyLiteral
        } else {
            "markdown" to DocumentFormat.Markdown
        }
        val atoms = listOf(
            Normalizer.normalize("Đêm ở Huế", Normalizer.Form.NFC),
            Normalizer.normalize("Đêm ở Huế", Normalizer.Form.NFD),
            Normalizer.normalize("Buền chiều mưa", Normalizer.Form.NFD),
            "# Tiêu đề không suy diễn",
            "\tThụt đầu dòng thơ",
            "   ",
            "",
            "Chữ có %2f và %252e và ..\\path",
            "Liên kết trong văn bản https://vink.forum.evil.com/w/123",
            "Trăng 🌙 sách 📖",
            "  khoảng trắng hai đầu  ",
        )
        val endings = listOf("\n", "\r\n", "\n\n", "\r")
        val lineCount = rng.nextInt(2, 8)
        val body = buildString {
            repeat(lineCount) { i ->
                if (i > 0) append(endings[rng.nextInt(endings.size)])
                append(atoms[rng.nextInt(atoms.size)])
            }
        }
        // Construct a guaranteed NFC vs NFD pair so we explicitly assert Document does NOT normalize.
        val sampleLine = "Đêm ở Huế — tiếng đàn bầu"
        val nfc = Normalizer.normalize(sampleLine, Normalizer.Form.NFC)
        val nfd = Normalizer.normalize(sampleLine, Normalizer.Form.NFD)
        return DocumentSourceCase(
            formatToken = token,
            expectedFormat = expectedFormat,
            source = body,
            nfcVariant = nfc,
            nfdVariant = nfd,
        )
    }

    @Test
    fun documentSourcePreservesUnicodeLineEndingsAndUrlSpecialCharsVerbatim() {
        val config = PropertyConfig.resolve(defaultCases = 150, defaultMaxSteps = 4, seedSalt = 0x24L)
        val stats = PropertyRunner.check(
            propertyName = "vink.mobile.core.reader.ReaderLinkPropertyTest.documentSourcePreservesUnicodeLineEndingsAndUrlSpecialCharsVerbatim",
            config = config,
            generate = { rng, _ -> generateDocumentSourceCase(rng) },
            stepCount = { 4 },
            shrink = { orig, violation, budget, eval ->
                PropertyRunner.shrinkCandidates(
                    original = orig,
                    initialViolation = violation,
                    maxAttempts = budget,
                    candidates = { c ->
                        sequence {
                            if (c.source.length > 1) {
                                yield(c.copy(source = c.source.substring(0, c.source.length / 2)))
                                yield(c.copy(source = c.source.substring(c.source.length / 2)))
                            }
                        }
                    },
                    evaluate = eval,
                )
            },
            format = { c, _ ->
                "format=${c.formatToken}\nsource=${PropertyRunner.escapeForDiagnostic(c.source)}"
            },
            evaluate = { c ->
                // Step 1: Document.fromPublication keeps exact code units and UTF-8 bytes without inferring markup.
                val doc = Document.fromPublication(c.formatToken, c.source)
                    ?: return@check PropertyViolation(1, "document-from-publication", "non-null Document", "null")
                if (doc.format != c.expectedFormat) {
                    return@check PropertyViolation(1, "document-format", "${c.expectedFormat}", "${doc.format}")
                }
                if (doc.source != c.source || !doc.source.encodeToByteArray().contentEquals(c.source.encodeToByteArray())) {
                    return@check PropertyViolation(
                        1,
                        "document-verbatim-source",
                        PropertyRunner.escapeForDiagnostic(c.source),
                        PropertyRunner.escapeForDiagnostic(doc.source),
                    )
                }

                // Step 2: Unknown/cased format tokens are refused (never guessed from text).
                val invalidToken = c.formatToken.uppercase()
                if (Document.fromPublication(invalidToken, c.source) != null) {
                    return@check PropertyViolation(2, "unknown-format-refused", "null for '$invalidToken'", "non-null")
                }

                // Step 3: NFC and NFD text stay distinct in Document (unlike URL slugs where both map to same WorkId).
                val nfcDoc = Document(c.expectedFormat, c.nfcVariant!!)
                val nfdDoc = Document(c.expectedFormat, c.nfdVariant!!)
                if (nfcDoc == nfdDoc || nfcDoc.source == nfdDoc.source) {
                    return@check PropertyViolation(
                        3,
                        "document-does-not-normalize-nfc-nfd",
                        "Document(NFC) != Document(NFD)",
                        "NFC and NFD collapsed to equal Document",
                    )
                }

                // Step 4: Passing Document through Publication and ReaderState preserves source verbatim.
                val work = WorkId("work-doc")
                val pub1 = Publication(
                    workId = work,
                    revisionId = RevisionId("rev-1"),
                    title = "Tựa",
                    authorDisplayName = "Tác giả",
                    author = null,
                    publishedAtRfc3339 = "2026-12-20T00:00:00Z",
                    document = doc,
                    tags = emptyList(),
                    childTags = emptyList(),
                )
                val opened = ReaderState.mount(work)
                val shown = opened.state.complete(opened.load!!, ReaderOutcome.Published(pub1))
                val shownDoc = (shown.content as? ReaderOutcome.Published)?.publication?.document
                if (shownDoc != doc || shownDoc.source != c.source) {
                    return@check PropertyViolation(
                        4,
                        "reader-state-preserves-document-verbatim",
                        PropertyRunner.escapeForDiagnostic(c.source),
                        shownDoc?.source?.let(PropertyRunner::escapeForDiagnostic) ?: "null",
                    )
                }
                null
            },
        )
        assertTrue(stats.casesExecuted == config.cases)
    }
}
