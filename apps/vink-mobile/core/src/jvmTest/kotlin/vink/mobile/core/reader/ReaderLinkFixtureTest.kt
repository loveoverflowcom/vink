package vink.mobile.core.reader

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertIs
import kotlin.test.assertTrue
import vink.mobile.core.WorkId
import vink.mobile.core.lifecycle.FixtureJson

/**
 * Replays the shared canonical URL contract fixture (`docs/architecture/canonical-urls-fixtures.json`)
 * directly in place so Kotlin Reader link parsing stays aligned with Web, SSR and Cloudflare Edge.
 */
class ReaderLinkFixtureTest {
    private val fixtureFile = File(
        System.getProperty("vink.canonicalUrlFixtures")
            ?: error("vink.canonicalUrlFixtures is set by the :core jvmTest task"),
    )

    @Suppress("UNCHECKED_CAST")
    private fun Any?.obj() = this as Map<String, Any?>

    @Suppress("UNCHECKED_CAST")
    private fun Any?.list() = this as List<Any?>

    @Test
    fun sharedCanonicalFixturesMatchMobileReaderAndPrivacyBoundaries() {
        val root = FixtureJson.parse(fixtureFile.readText()).obj()

        val readerDocuments = root.getValue("reader_documents").list()
        assertTrue(readerDocuments.isNotEmpty())
        for (rawEntry in readerDocuments) {
            val entry = rawEntry.obj()
            val expectedId = WorkId(entry.getValue("id") as String)
            val inputPath = entry.getValue("input") as String
            val inputParsed = assertIs<VinkLink.Reader>(VinkLinks.parse("https://vink.forum$inputPath"), inputPath)
            assertEquals(expectedId, inputParsed.workId, inputPath)

            val location = entry["location"] as String?
            if (location != null) {
                val locParsed = assertIs<VinkLink.Reader>(VinkLinks.parse("https://vink.forum$location"), location)
                assertEquals(expectedId, locParsed.workId, location)
            }
        }

        val slugVectors = root.getValue("slug_vectors").list()
        val sampleId = "33333333-3333-4333-8333-333333333333"
        for (rawEntry in slugVectors) {
            val entry = rawEntry.obj()
            val source = entry.getValue("input") as String
            if (source.isNotBlank()) {
                val slug = source.replace(" ", "%20")
                val input = assertIs<VinkLink.Reader>(VinkLinks.parse("https://vink.forum/w/$sampleId/$slug"))
                assertEquals(WorkId(sampleId), input.workId, source)
            }
            val expectedSlug = entry.getValue("expected") as String
            val parsed = assertIs<VinkLink.Reader>(
                VinkLinks.parse("https://vink.forum/w/$sampleId/$expectedSlug"),
                expectedSlug,
            )
            assertEquals(WorkId(sampleId), parsed.workId, expectedSlug)
        }

        for (rawEntry in root.getValue("static_redirects").list()) {
            val entry = rawEntry.obj()
            val input = entry.getValue("input") as String
            val parsed = VinkLinks.parse("https://vink.forum$input")
            if (entry.getValue("private") as Boolean) {
                assertEquals(LinkRejection.ForbiddenPath, assertIs<VinkLink.Rejected>(parsed, input).reason, input)
            } else {
                val location = entry.getValue("location") as String
                assertEquals(VinkLink.WebFallback("https://vink.forum$location"), parsed, input)
            }
        }

        for (rawEntry in root.getValue("private_documents").list()) {
            val entry = rawEntry.obj()
            val url = entry.getValue("url") as String
            val isPrivate = entry.getValue("private") as Boolean
            val parsed = VinkLinks.parse("https://vink.forum$url")
            if (isPrivate) {
                assertIs<VinkLink.Rejected>(parsed, "private fixture $url must be rejected")
            } else {
                assertTrue(parsed !is VinkLink.Rejected, "public fixture $url must be accepted: $parsed")
            }
        }

        for (rawEntry in root.getValue("staff_redirects").list()) {
            val entry = rawEntry.obj()
            val input = entry.getValue("input") as String
            if (input == "/") continue
            val rejected = assertIs<VinkLink.Rejected>(VinkLinks.parse("https://vink.forum$input"), input)
            assertEquals(LinkRejection.ForbiddenPath, rejected.reason, input)
        }

        for (rawEntry in root.getValue("no_static_redirect").list()) {
            val path = rawEntry as String
            val parsed = VinkLinks.parse("https://vink.forum$path")
            when {
                path == "/tac-pham/33333333-3333-4333-8333-333333333333" ->
                    assertIs<VinkLink.Reader>(parsed, path)
                path == "/privacy" || path == "/terms" ->
                    assertEquals(VinkLink.WebFallback("https://vink.forum$path"), parsed, path)
                path in setOf(
                    "/",
                    "/bo-suu-tap/33333333-3333-4333-8333-333333333333",
                    "/the/th%C6%A1",
                    "/@an-nhien",
                    "/@an-nhien/nguoi-theo-doi",
                    "/@an-nhien/dang-theo-doi",
                ) -> assertIs<VinkLink.WebFallback>(parsed, path)
                else -> assertIs<VinkLink.Rejected>(parsed, path)
            }
        }
    }
}
