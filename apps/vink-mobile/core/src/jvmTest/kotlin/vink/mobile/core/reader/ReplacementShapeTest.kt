package vink.mobile.core.reader

import java.lang.reflect.Modifier
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * Pins the public data each replacement page may carry. A field added to one of them (a title,
 * the document, tags…) fails here before any renderer could show it.
 */
class ReplacementShapeTest {
    private fun fields(type: Class<*>): Set<String> =
        type.declaredFields.filterNot { Modifier.isStatic(it.modifiers) }.map { it.name }.toSet()

    @Test
    fun replacementPagesHoldOnlyTheirPublicFacts() {
        val allowed = mapOf(
            ReaderOutcome.Hidden::class.java to setOf("workId"),
            ReaderOutcome.AuthorDeleted::class.java to setOf("workId"),
            ReaderOutcome.ReviewWithdrawn::class.java to setOf("workId", "authorName", "accountKind"),
        )
        for ((type, names) in allowed) {
            assertEquals(names, fields(type), type.simpleName)
            assertTrue(Modifier.isFinal(type.modifiers), "${type.simpleName} must be final: no subclass adds a body")
        }
    }

    @Test
    fun onlyThePublishedOutcomeHoldsAPublication() {
        assertEquals(setOf("publication"), fields(ReaderOutcome.Published::class.java))
    }
}
