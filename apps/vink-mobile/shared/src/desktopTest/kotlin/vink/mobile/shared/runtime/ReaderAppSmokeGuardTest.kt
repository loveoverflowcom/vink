package vink.mobile.shared.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull

/**
 * Non-opt-in preflight guard tests for AC-01 (`#1184`): verify that unset opt-in skips network
 * access, non-loopback/malformed origins fail before any request, and seed mismatches refuse
 * before issuing `POST …/publication/set-private`.
 */
class ReaderAppSmokeGuardTest {
    @Test
    fun unsetEnvVarReturnsNullAndValidLoopbackOriginPasses() {
        assertNull(ReaderAppSmokeHarness.resolveOptInOrigin(null))
        assertEquals(
            "http://127.0.0.1:19060",
            ReaderAppSmokeHarness.resolveOptInOrigin("http://127.0.0.1:19060"),
        )
    }

    @Test
    fun nonLoopbackAndMalformedOriginsAreRejectedBeforeNetwork() {
        val forbidden = listOf(
            "",
            "   ",
            "https://vink.forum",
            "https://127.0.0.1:19060",
            "http://localhost:19060",
            "http://[::1]:19060",
            "http://192.168.1.10:19060",
            "http://127.0.0.1",
            "http://127.0.0.1:0",
            "http://127.0.0.1:019060",
            "http://127.0.0.1:65536",
            "http://127.0.0.1:19060/",
            "http://127.0.0.1:19060/api/v1",
            "http://127.0.0.1:19060?probe=1",
            "http://127.0.0.1:19060#frag",
            "http://user@127.0.0.1:19060",
            "http://127.0.0.1.evil.test:19060",
        )
        for (raw in forbidden) {
            assertFailsWith<IllegalArgumentException>("Expected origin rejection for '$raw'") {
                ReaderAppSmokeHarness.resolveOptInOrigin(raw)
            }
            assertFailsWith<IllegalArgumentException>("Expected session rejection for '$raw'") {
                ReaderAppSmokeHarness.createSession(raw)
            }
        }
    }

    @Test
    fun seedMismatchesFailBeforeAnySetPrivateWrite() {
        for (scenario in listOf(
            SmokeLoopbackScenario.AlreadyHidden,
            SmokeLoopbackScenario.WrongRevision,
            SmokeLoopbackScenario.WrongTitle,
            SmokeLoopbackScenario.WrongMime,
        )) {
            ReaderAppSmokeHarness.withLoopbackServer(scenario) { session, server ->
                assertFailsWith<AssertionError>("Expected seed verification failure for $scenario") {
                    session.verifyPublishedSeed()
                }
                assertEquals(0, server.setPrivateCalls, "Must not call set-private on $scenario")
                assertEquals(0, session.setPrivateCallCount, "Probe must record 0 writes on $scenario")
            }
        }
    }

    @Test
    fun setPrivateRequiresPriorSeedVerificationAndRunsAtMostOnce() {
        ReaderAppSmokeHarness.withLoopbackServer(SmokeLoopbackScenario.PublishedThenHidden) { session, server ->
            assertFailsWith<IllegalStateException> {
                session.hideAndVerifyHidden()
            }
            assertEquals(0, server.setPrivateCalls)

            session.verifyPublishedSeed()
            session.hideAndVerifyHidden()
            assertEquals(1, server.setPrivateCalls)
            assertEquals(1, session.setPrivateCallCount)

            assertFailsWith<IllegalStateException> {
                session.hideAndVerifyHidden()
            }
            assertEquals(1, server.setPrivateCalls)
            assertEquals(1, session.setPrivateCallCount)
        }
    }

    @Test
    fun hiddenResponseWithoutNoStoreIsRejected() {
        ReaderAppSmokeHarness.withLoopbackServer(SmokeLoopbackScenario.HiddenMissingNoStore) { session, server ->
            session.verifyPublishedSeed()
            assertFailsWith<AssertionError> {
                session.hideAndVerifyHidden()
            }
            assertEquals(1, server.setPrivateCalls)
        }
    }
}
