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

val ktorVersion = "3.6.2"

// Use the compiler only at build time. Limit generation to Reader and its transitive types.
val wireVersion = "7.2.2"
val wireCompiler by configurations.creating { isCanBeConsumed = false }
dependencies { wireCompiler("com.squareup.wire:wire-compiler:$wireVersion") }

val contract = layout.projectDirectory.dir("../../../services/vink-app/contracts/http/v1")
val generateReaderProtos by tasks.registering(JavaExec::class) {
    val schema = contract.dir("proto")
    val output = layout.buildDirectory.dir("generated/reader")
    inputs.files(schema.asFileTree.matching { include("**/*.proto") })
        .withPathSensitivity(PathSensitivity.RELATIVE)
    outputs.dir(output)
    classpath = wireCompiler
    mainClass.set("com.squareup.wire.WireCompiler")
    args(
        "--proto_path=${schema.asFile}",
        "--kotlin_out=${output.get().asFile}",
        "--includes=vink.product.publication.v1.ReaderResponse",
        "vink/product/publication/v1/publication.proto",
        "vink/product/common/v1/common.proto",
        "vink/product/writing/v1/writing.proto",
    )
    doFirst { output.get().asFile.deleteRecursively() }
}

kotlin {
    jvm("desktop") { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
    if (nativeTargets) {
        androidTarget { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
        iosArm64()
        iosSimulatorArm64()
    }
    sourceSets {
        commonMain { kotlin.srcDir(generateReaderProtos) }
        commonMain.dependencies {
            implementation("com.squareup.wire:wire-runtime:$wireVersion")
            implementation("io.ktor:ktor-client-core:$ktorVersion")
            api("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.11.0")
            api(project(":core"))
            implementation(project(":ui"))
            implementation(libs.jetbrains.markdown)
        }
        commonTest.dependencies {
            implementation(kotlin("test"))
            implementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.11.0")
        }
        for (target in listOfNotNull("desktopMain", if (nativeTargets) "androidMain" else null)) {
            getByName(target).apply {
                kotlin.srcDir("src/okHttpMain/kotlin")
                dependencies { implementation("io.ktor:ktor-client-okhttp:$ktorVersion") }
            }
        }
        if (nativeTargets) {
            iosMain.dependencies { implementation("io.ktor:ktor-client-darwin:$ktorVersion") }
        }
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

tasks.named<Test>("desktopTest") {
    // A real App changes between runs even when the test classes do not.
    val smokeOrigin = providers.environmentVariable("VINK_READER_SMOKE_ORIGIN")
    inputs.property("readerSmokeOrigin", smokeOrigin.orElse(""))
    outputs.upToDateWhen { !smokeOrigin.isPresent }
    outputs.doNotCacheIf("Uses a live Reader endpoint") { smokeOrigin.isPresent }
    val fixtures = contract.dir("fixtures")
    inputs.files(fixtures.asFileTree.matching { include("reader.*.pb") })
        .withPathSensitivity(PathSensitivity.RELATIVE)
    systemProperty("vink.readerFixtures", fixtures.asFile.absolutePath)
    val titleAuthorityFixtures = layout.projectDirectory.dir("../../../services/vink-app/tests/fixtures/title-authority")
    inputs.files(titleAuthorityFixtures.asFileTree.matching { include("*.json") })
        .withPathSensitivity(PathSensitivity.RELATIVE)
    systemProperty("vink.titleAuthorityFixtures", titleAuthorityFixtures.asFile.absolutePath)
}
