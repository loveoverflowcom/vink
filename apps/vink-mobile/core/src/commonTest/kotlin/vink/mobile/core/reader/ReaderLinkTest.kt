package vink.mobile.core.reader

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import vink.mobile.core.WorkId

class ReaderLinkTest {
    private val sampleUuid = "abcdefab-3333-4333-8333-333333333333"
    private val upperUuid = sampleUuid.uppercase()
    private val otherUuid = "44444444-4444-4444-8444-444444444444"
    private val thirdUuid = "55555555-5555-4555-8555-555555555555"

    @Test
    fun resolvesCanonicalLegacyStaleAndUnicodeSlugsToWorkId() {
        val cases = listOf(
            "https://vink.forum/w/$sampleUuid",
            "https://vink.forum/w/$sampleUuid/",
            "https://vink.forum/w/$sampleUuid/mau-mua-tren-pho-cu",
            "https://vink.forum/w/$sampleUuid/ten-cu-da-doi/",
            "https://vink.forum/w/$upperUuid/ten-cu",
            "https://vink.forum:443/w/$sampleUuid/slug-cu",
            "https://VINK.FORUM/w/$sampleUuid/slug",
            "https://vink.forum/tac-pham/$sampleUuid",
            "https://vink.forum/tac-pham/$sampleUuid/",
            "https://vink.forum/tac-pham/$upperUuid",
            "https://vink.forum/w/$sampleUuid/Đêm%20—%20ở%20Huế!",
            "https://vink.forum/w/$sampleUuid/%C4%90%C3%AAm-%E1%BB%9F-Hu%E1%BA%BF",
            "https://vink.forum/w/$sampleUuid/Đe\u0302m-o\u031b\u0309-Hue\u0302\u0301",
            "https://vink.forum/w/$sampleUuid/%C4%90e%CC%82m-o%CC%9B%CC%89-Hue%CC%82%CC%81",
        )
        for (raw in cases) {
            val parsed = assertIs<VinkLink.Reader>(VinkLinks.parse(raw), raw)
            assertEquals(WorkId(sampleUuid), parsed.workId, raw)
        }
    }

    @Test
    fun extractsAllowlistedReaderContextAndDropsNextOrUnknownParams() {
        val canonical = assertIs<VinkLink.Reader>(
            VinkLinks.parse(
                "https://vink.forum/w/$sampleUuid/slug?comment=$otherUuid&endorsement-revision=$thirdUuid&collection=$otherUuid&collection-cursor=cur_1&next=https%3A%2F%2Fevil.invalid&utm=1#comment-$otherUuid",
            ),
        )
        assertEquals(WorkId(sampleUuid), canonical.workId)
        assertEquals(
            ReaderLinkContext(
                commentId = otherUuid,
                endorsementRevisionId = thirdUuid,
                collectionId = otherUuid,
                collectionCursor = "cur_1",
                fragment = "comment-$otherUuid",
            ),
            canonical.context,
        )

        val legacy = assertIs<VinkLink.Reader>(
            VinkLinks.parse(
                "https://vink.forum/tac-pham/$sampleUuid?nhan-xet=$otherUuid&ban-tham=$thirdUuid&bo-suu-tap=$otherUuid&trang-bo-suu-tap=c2#work-endorsement",
            ),
        )
        assertEquals(
            ReaderLinkContext(
                commentId = otherUuid,
                endorsementRevisionId = thirdUuid,
                collectionId = otherUuid,
                collectionCursor = "c2",
                fragment = "work-endorsement",
            ),
            legacy.context,
        )

        val droppedInvalid = assertIs<VinkLink.Reader>(
            VinkLinks.parse(
                "https://vink.forum/w/$sampleUuid?comment=not-uuid&comment=$otherUuid&next=%2Fdesk#unknown-anchor",
            ),
        )
        assertEquals(ReaderLinkContext(), droppedInvalid.context)
    }

    @Test
    fun rejectsWrongSchemeHostPortCredentialsEncodingAndPrivateOrAdminRoutes() {
        val refused = mapOf(
            "" to LinkRejection.InvalidSyntax,
            " https://vink.forum/w/$sampleUuid" to LinkRejection.InvalidSyntax,
            "https://vink.forum/w/$sampleUuid\n" to LinkRejection.InvalidSyntax,
            "https://vink.forum/w/$sampleUuid\\extra" to LinkRejection.InvalidSyntax,
            "httpſ://vink.forum/w/$sampleUuid" to LinkRejection.UnsupportedScheme,
            "https://vınk.forum/w/$sampleUuid" to LinkRejection.UnsupportedHost,
            "https://vink.forum/%77/$sampleUuid" to LinkRejection.UnsupportedPath,
            "https://vink.forum/tac%2Dpham/$sampleUuid" to LinkRejection.UnsupportedPath,
            "https://vink.forum/w/$sampleUuid/\uD800" to LinkRejection.UnsafeEncoding,
            "http://vink.forum/w/$sampleUuid" to LinkRejection.UnsupportedScheme,
            "vink://vink.forum/w/$sampleUuid" to LinkRejection.UnsupportedScheme,
            "javascript:alert(1)" to LinkRejection.UnsupportedScheme,
            "/w/$sampleUuid" to LinkRejection.UnsupportedScheme,
            "//vink.forum/w/$sampleUuid" to LinkRejection.UnsupportedScheme,
            "https://www.vink.forum/w/$sampleUuid" to LinkRejection.UnsupportedHost,
            "https://admin.vink.forum/members" to LinkRejection.UnsupportedHost,
            "https://vink.forum.evil.com/w/$sampleUuid" to LinkRejection.UnsupportedHost,
            "https://notvink.forum/w/$sampleUuid" to LinkRejection.UnsupportedHost,
            "https://vink.forum./w/$sampleUuid" to LinkRejection.UnsupportedHost,
            "https://vink.forum:80/w/$sampleUuid" to LinkRejection.UnsupportedPort,
            "https://vink.forum:8443/w/$sampleUuid" to LinkRejection.UnsupportedPort,
            "https://vink.forum:/w/$sampleUuid" to LinkRejection.UnsupportedPort,
            "https://vink.forum:0443/w/$sampleUuid" to LinkRejection.UnsupportedPort,
            "https://user:pass@vink.forum/w/$sampleUuid" to LinkRejection.CredentialsForbidden,
            "https://vink.forum@evil.com/w/$sampleUuid" to LinkRejection.CredentialsForbidden,
            "https://vink.forum/w/mau-mua-tren-pho-cu" to LinkRejection.InvalidWorkId,
            "https://vink.forum/w/123" to LinkRejection.InvalidWorkId,
            "https://vink.forum/w/%61bcdefab-3333-4333-8333-333333333333" to LinkRejection.InvalidWorkId,
            "https://vink.forum/tac-pham/mau-mua-tren-pho-cu" to LinkRejection.InvalidWorkId,
            "https://vink.forum/w" to LinkRejection.UnsupportedPath,
            "https://vink.forum/w/$sampleUuid/slug/extra" to LinkRejection.UnsupportedPath,
            "https://vink.forum/tac-pham" to LinkRejection.UnsupportedPath,
            "https://vink.forum/tac-pham/$sampleUuid/extra" to LinkRejection.UnsupportedPath,
            "https://vink.forum/W/$sampleUuid" to LinkRejection.UnsupportedPath,
            "https://vink.forum/w/$sampleUuid%2fextra" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid%2F..%2Fme" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid%5c.." to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/%252e%252e/$sampleUuid" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid/%252f" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid/.." to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid/." to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w//$sampleUuid" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid/%E0%A4%A" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid?comment=%252f" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/w/$sampleUuid?comment=%2f" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/?q=%E0%A4%A" to LinkRejection.UnsafeEncoding,
            "https://vink.forum/me" to LinkRejection.ForbiddenPath,
            "https://vink.forum/toi" to LinkRejection.ForbiddenPath,
            "https://vink.forum/settings/privacy" to LinkRejection.ForbiddenPath,
            "https://vink.forum/settings/privacy/" to LinkRejection.ForbiddenPath,
            "https://vink.forum/%73ettings/privacy" to LinkRejection.ForbiddenPath,
            "https://vink.forum/privacy/extra" to LinkRejection.UnsupportedPath,
            "https://vink.forum/terms-and-conditions" to LinkRejection.UnsupportedPath,
            "https://vink.forum/%70rivacy" to LinkRejection.UnsupportedPath,
            "https://vink.forum/desk/$sampleUuid" to LinkRejection.ForbiddenPath,
            "https://vink.forum/ban-viet/$sampleUuid" to LinkRejection.ForbiddenPath,
            "https://vink.forum/notifications" to LinkRejection.ForbiddenPath,
            "https://vink.forum/thong-bao" to LinkRejection.ForbiddenPath,
            "https://vink.forum/tac-pham/$sampleUuid/tham/$otherUuid" to LinkRejection.ForbiddenPath,
            "https://vink.forum/@an-nhien/da-luu" to LinkRejection.ForbiddenPath,
            "https://vink.forum/?mode=following" to LinkRejection.ForbiddenPath,
            "https://vink.forum/members" to LinkRejection.ForbiddenPath,
            "https://vink.forum/thanh-vien" to LinkRejection.ForbiddenPath,
            "https://vink.forum/moderation/cases/$sampleUuid" to LinkRejection.ForbiddenPath,
            "https://vink.forum/kiem-duyet" to LinkRejection.ForbiddenPath,
            "https://vink.forum/feedback" to LinkRejection.ForbiddenPath,
            "https://vink.forum/phan-hoi" to LinkRejection.ForbiddenPath,
            "https://vink.forum/system/analytics" to LinkRejection.ForbiddenPath,
            "https://vink.forum/he-thong" to LinkRejection.ForbiddenPath,
            "https://vink.forum/api/v1/works/$sampleUuid/reader" to LinkRejection.ForbiddenPath,
            "https://vink.forum/health/ready" to LinkRejection.ForbiddenPath,
            "https://vink.forum/pkg/vink.js" to LinkRejection.ForbiddenPath,
            "https://vink.forum/.well-known/assetlinks.json" to LinkRejection.ForbiddenPath,
            "https://vink.forum/sitemap.xml" to LinkRejection.ForbiddenPath,
            "https://vink.forum/explore" to LinkRejection.UnsupportedPath,
            "https://vink.forum/login" to LinkRejection.UnsupportedPath,
            "https://vink.forum/ban-vietnam" to LinkRejection.UnsupportedPath,
        )
        for ((raw, expectedReason) in refused) {
            val result = assertIs<VinkLink.Rejected>(VinkLinks.parse(raw), raw)
            assertEquals(expectedReason, result.reason, raw)
        }
    }

    @Test
    fun nonReaderPublicWebRoutesReturnSanitizedWebFallbackWithoutLoopingToReader() {
        val fallbacks = mapOf(
            "https://vink.forum" to "https://vink.forum/",
            "https://vink.forum/" to "https://vink.forum/",
            "https://vink.forum/?q=m%C6%B0a&next=https%3A%2F%2Fevil.com" to "https://vink.forum/?q=m%C6%B0a",
            "https://vink.forum/?q=📖" to "https://vink.forum/?q=%F0%9F%93%96",
            "https://vink.forum/?q=100%25" to "https://vink.forum/?q=100%25",
            "https://vink.forum/tags/$sampleUuid/tho?tag=ma&tag=m%C3%A1&cursor=c&next=%2Fme" to
                "https://vink.forum/tags/$sampleUuid/tho?tag=ma&tag=m%C3%A1&cursor=c",
            "https://vink.forum/bo-suu-tap/$sampleUuid?trang-bo-suu-tap=c&next=%2Fme" to
                "https://vink.forum/bo-suu-tap/$sampleUuid?collection-cursor=c",
            "https://vink.forum/@an-nhien" to "https://vink.forum/@an-nhien",
            "https://vink.forum/@an-nhien/followers" to "https://vink.forum/@an-nhien/followers",
            "https://vink.forum/@an-nhien/nguoi-theo-doi" to "https://vink.forum/@an-nhien/nguoi-theo-doi",
            "https://vink.forum/collections/$sampleUuid/tho-mua" to "https://vink.forum/collections/$sampleUuid/tho-mua",
            "https://vink.forum/bo-suu-tap/$sampleUuid" to "https://vink.forum/bo-suu-tap/$sampleUuid",
            "https://vink.forum/tags/$sampleUuid/tho" to "https://vink.forum/tags/$sampleUuid/tho",
            "https://vink.forum/the/th%C6%A1" to "https://vink.forum/the/th%C6%A1",
        )
        for ((raw, expectedUrl) in fallbacks) {
            val result = assertIs<VinkLink.WebFallback>(VinkLinks.parse(raw), raw)
            assertEquals(expectedUrl, result.safeWebUrl, raw)
        }
    }
}
