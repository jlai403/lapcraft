package io.github.jlai403.lapcraft.community.api

import io.github.jlai403.lapcraft.community.support.ConformanceActorHandle
import io.github.jlai403.lapcraft.community.support.ConformanceHarness
import io.github.jlai403.lapcraft.community.support.ConformanceSession
import io.github.jlai403.lapcraft.community.support.ConformanceStart
import io.github.jlai403.lapcraft.community.support.ConformanceStep
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.JsonPrimitive
import org.junit.jupiter.api.Assertions.assertEquals
import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.Test
import org.junit.jupiter.api.assertThrows
import org.junit.jupiter.api.condition.EnabledIfEnvironmentVariable

@EnabledIfEnvironmentVariable(named = "LAPCRAFT_TEST_API_URL", matches = ".+")
class CommunityConformanceTest {
    private val baseUrl: String get() = System.getenv("LAPCRAFT_TEST_API_URL")

    @Test
    fun `runs shared api conformance cases`() = runBlocking {
        val harness = ConformanceHarness(baseUrl)
        val cases = harness.cases()
        assertTrue(cases.isNotEmpty(), "no conformance cases were returned")
        for (conformanceCase in cases) {
            val session = ConformanceSession(baseUrl, harness, harness.start(conformanceCase.id))
            conformanceCase.steps.forEachIndexed { index, step ->
                val actual = session.execute(step)
                assertEquals(
                    step.expect,
                    actual,
                    "conformance case ${conformanceCase.id} step $index (${step.call}) as ${step.actor}",
                )
            }
        }
    }

    @Test
    fun `rejects unknown conformance actions`() {
        val harness = ConformanceHarness(baseUrl)
        val start = ConformanceStart(
            actors = mapOf(
                "owner" to ConformanceActorHandle("acct-owner", "owner@example.com", "Owner_One", "token-owner"),
            ),
            laps = emptyMap(),
        )
        val session = ConformanceSession(baseUrl, harness, start)
        val step = ConformanceStep("owner", "unknownAction", expect = JsonPrimitive(true))

        val error = assertThrows<IllegalArgumentException> { runBlocking { session.execute(step) } }

        assertTrue(error.message.orEmpty().contains("unsupported conformance action"), error.message)
    }
}
