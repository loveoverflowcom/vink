import org.gradle.api.artifacts.component.ModuleComponentIdentifier
import org.gradle.api.artifacts.component.ProjectComponentIdentifier
import org.gradle.api.tasks.testing.logging.TestExceptionFormat
import org.gradle.api.tasks.testing.logging.TestLogEvent
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// `:core` — identities, models and state of the mobile product in pure Kotlin. No Compose,
// HTTP, Protobuf or platform API: the JVM target runs its tests from a JDK alone, and iOS
// targets compile the same commonMain on macOS when native targets are opted in.
plugins {
    kotlin("multiplatform")
}

val nativeTargets = providers.gradleProperty("vink.ui.nativeTargets").orNull == "true"

kotlin {
    // Android consumers resolve this JVM variant; core needs no Android plugin or SDK.
    jvm { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
    if (nativeTargets) {
        iosArm64()
        iosSimulatorArm64()
    }
    sourceSets {
        commonTest.dependencies { implementation(kotlin("test")) }
    }
}

// Production graph guard. Core's main compilations may resolve only the Kotlin standard
// library: any other module or project (Compose, Ktor, Protobuf, `:ui`, `:shared`…) is refused.
// Source-level references are guarded by `cargo xtask verify static repo` (checks::mobile).
fun coreRefusal(component: String): String? = when {
    component.startsWith("project ") -> "core depends on no project"
    component.startsWith("org.jetbrains.kotlin:kotlin-stdlib") -> null
    component == "org.jetbrains:annotations" -> null
    else -> "core allows only the Kotlin standard library"
}

val verifyDependencyGraph by tasks.registering {
    group = "verification"
    description = "Fails when a production classpath of :core resolves anything but kotlin-stdlib."
    doLast {
        // Lawful and unlawful examples keep the rule honest before it judges the real graph.
        check(coreRefusal("org.jetbrains.kotlin:kotlin-stdlib") == null)
        check(coreRefusal("org.jetbrains:annotations") == null)
        listOf(
            "org.jetbrains.compose.runtime:runtime",
            "io.ktor:ktor-client-core",
            "com.google.protobuf:protobuf-kotlin",
            "com.squareup.wire:wire-runtime",
            "org.jetbrains.kotlinx:kotlinx-serialization-protobuf",
            "project :ui",
            "project :shared",
        ).forEach { check(coreRefusal(it) != null) { "rule must refuse $it" } }

        val problems = mutableListOf<String>()
        var inspected = 0
        kotlin.targets.flatMap { it.compilations }
            .filterNot { it.name.contains("test", ignoreCase = true) }
            .flatMap { listOfNotNull(it.compileDependencyConfigurationName, it.runtimeDependencyConfigurationName) }
            .distinct()
            .forEach { name ->
                inspected++
                val graph = configurations.getByName(name).incoming.resolutionResult
                graph.allComponents
                    .filter { it.id != graph.root.id }
                    .forEach { node ->
                        val component = when (val id = node.id) {
                            is ProjectComponentIdentifier -> "project ${id.projectPath}"
                            is ModuleComponentIdentifier -> "${id.group}:${id.module}"
                            else -> id.displayName
                        }
                        coreRefusal(component)?.let { problems += "$name: $component — $it" }
                    }
            }
        check(inspected > 0) { "no production classpath of :core was inspected" }
        if (problems.isNotEmpty()) throw GradleException(problems.distinct().joinToString("\n"))
        logger.lifecycle(":core production graph: $inspected classpaths, Kotlin standard library only")
    }
}

tasks.named("check") { dependsOn(verifyDependencyGraph) }

// The read lifecycle replays the Web Quint vectors in place (#1057): a regenerated fixture
// reruns the JVM tests, and no copy can drift from the oracle.
val readLifecycleVectors = layout.projectDirectory.dir("../../vink-web/behavior")
val canonicalUrlFixtures = layout.projectDirectory.file("../../../docs/architecture/canonical-urls-fixtures.json")
val readingLanguageVectors = layout.projectDirectory.file("../../../docs/domains/public-reading/reading-language-vectors.json")
tasks.named<Test>("jvmTest") {
    testLogging {
        events(TestLogEvent.FAILED)
        exceptionFormat = TestExceptionFormat.FULL
        showExceptions = true
        showCauses = true
        showStackTraces = true
        showStandardStreams = false
    }
    inputs.files(readLifecycleVectors.asFileTree.matching { include("read-lifecycle-*.json") })
        .withPropertyName("readLifecycleVectors")
        .withPathSensitivity(PathSensitivity.RELATIVE)
    inputs.file(canonicalUrlFixtures)
        .withPropertyName("canonicalUrlFixtures")
        .withPathSensitivity(PathSensitivity.RELATIVE)
    inputs.file(readingLanguageVectors)
        .withPropertyName("readingLanguageVectors")
        .withPathSensitivity(PathSensitivity.RELATIVE)
    systemProperty("vink.readLifecycleVectors", readLifecycleVectors.asFile.absolutePath)
    systemProperty("vink.canonicalUrlFixtures", canonicalUrlFixtures.asFile.absolutePath)
    systemProperty("vink.readingLanguageVectors", readingLanguageVectors.asFile.absolutePath)
    listOf("vink.pbt.seed", "vink.pbt.cases", "vink.pbt.maxSteps").forEach { key ->
        val value = providers.systemProperty(key).orElse(providers.gradleProperty(key)).orNull
        if (value != null) {
            systemProperty(key, value)
        }
    }
}
