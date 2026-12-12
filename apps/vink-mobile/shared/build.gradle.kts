import org.gradle.api.artifacts.component.ModuleComponentIdentifier
import org.gradle.api.artifacts.component.ProjectComponentIdentifier
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

// `:shared` — the mobile product's adapters (`vink.mobile.shared.data`), runtime
// (`vink.mobile.shared.runtime`) and Compose UI (`vink.mobile.shared.ui`), one package each.
// It renders with the real `:ui` theme and never depends on Preview or diagnostics.
plugins {
    kotlin("multiplatform")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

// Same opt-in as `:ui`: a JVM-only machine builds and tests without an Android SDK or Xcode.
val nativeTargets = providers.gradleProperty("vink.ui.nativeTargets").orNull == "true"
if (nativeTargets) apply(plugin = "com.android.library")

kotlin {
    jvm("desktop") { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
    if (nativeTargets) {
        androidTarget { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
        iosArm64()
        iosSimulatorArm64()
    }
    sourceSets {
        commonMain.dependencies {
            api(project(":core"))
            implementation(project(":ui"))
        }
        commonTest.dependencies { implementation(kotlin("test")) }
        val desktopTest by getting {
            dependencies {
                implementation(compose.desktop.currentOs)
                implementation(compose.desktop.uiTestJUnit4)
            }
        }
    }
}

if (nativeTargets) {
    extensions.configure<com.android.build.gradle.LibraryExtension>("android") {
        namespace = "vink.mobile.shared"
        compileSdk = 36
        defaultConfig { minSdk = 24 }
        compileOptions {
            sourceCompatibility = JavaVersion.VERSION_17
            targetCompatibility = JavaVersion.VERSION_17
        }
    }
}

// Production graph guard: every main classpath of every enabled target reaches `:core` and
// `:ui`, and none reaches Preview, diagnostics or a test library.
val requiredProjects = setOf("project :core", "project :ui")

fun sharedRefusal(component: String): String? = when {
    component in setOf("project :preview", "project :diagnostics", "project :androidDiagnostic") ->
        "Preview and diagnostics never enter the product"
    component.startsWith("junit:") || component.startsWith("org.junit") -> "a test library in production"
    component.substringAfter(':').startsWith("ui-test") -> "a test library in production"
    else -> null
}

val verifyDependencyGraph by tasks.registering {
    group = "verification"
    description = "Fails when a production classpath of :shared misses :core/:ui or reaches Preview/diagnostics."
    doLast {
        check(sharedRefusal("project :ui") == null && sharedRefusal("project :patterns") == null)
        check(sharedRefusal("org.jetbrains.compose.runtime:runtime") == null)
        listOf(
            "project :preview",
            "project :diagnostics",
            "project :androidDiagnostic",
            "junit:junit",
            "org.jetbrains.compose.ui:ui-test-junit4",
        ).forEach { check(sharedRefusal(it) != null) { "rule must refuse $it" } }

        val problems = mutableListOf<String>()
        var inspected = 0
        kotlin.targets.flatMap { it.compilations }
            .filterNot { it.name.contains("test", ignoreCase = true) }
            .flatMap { listOfNotNull(it.compileDependencyConfigurationName, it.runtimeDependencyConfigurationName) }
            .distinct()
            .forEach { name ->
                inspected++
                val graph = configurations.getByName(name).incoming.resolutionResult
                val components = graph.allComponents.filter { it.id != graph.root.id }.map { node ->
                    when (val id = node.id) {
                        is ProjectComponentIdentifier -> "project ${id.projectPath}"
                        is ModuleComponentIdentifier -> "${id.group}:${id.module}"
                        else -> id.displayName
                    }
                }.toSet()
                (requiredProjects - components).forEach { problems += "$name: misses $it" }
                components.forEach { c -> sharedRefusal(c)?.let { problems += "$name: $c — $it" } }
            }
        check(inspected > 0) { "no production classpath of :shared was inspected" }
        if (problems.isNotEmpty()) throw GradleException(problems.distinct().joinToString("\n"))
        logger.lifecycle(":shared production graph: $inspected classpaths reach :core and :ui, no Preview/diagnostics")
    }
}

tasks.named("check") { dependsOn(verifyDependencyGraph) }
