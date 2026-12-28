import com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget
import org.jetbrains.kotlin.gradle.dsl.JvmTarget
import groovy.json.JsonSlurper
import java.security.MessageDigest
import java.util.Base64

plugins {
    kotlin("multiplatform")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

// The diagnostic apps use the same pinned, lossless TTF derivatives as Desktop.
// The static iOS host is built by XcodeGen, so it also needs the resource folder in its app.
val diagnosticFonts = layout.buildDirectory.dir("generated/diagnostic-fonts/compose-resources/composeResources/vink.ui.preview.resources")
val fontSources = rootProject.layout.projectDirectory.dir("../../../apps/vink-preview/cmp/fonts")
val fontProvenance = rootProject.layout.projectDirectory.dir("../../../apps/vink-web/assets/fonts")
val prepareDiagnosticFonts by tasks.registering(Sync::class) {
    from(fontSources) {
        include("*.ttf")
        rename { it.replace('-', '_') }
        into("font")
    }
    from(fontProvenance) {
        include("OFL-*.txt", "provenance.json")
        into("files")
    }
    into(diagnosticFonts)
    doFirst {
        val manifest = JsonSlurper().parse(fontProvenance.file("provenance.json").asFile) as Map<*, *>
        val faces = (manifest["files"] as Map<*, *>).values.map { (it as Map<*, *>)["desktop"] as Map<*, *> }
        require(fontSources.asFile.listFiles()!!.filter { it.extension == "ttf" }.map { it.name }.toSet() == faces.map { it["file"] }.toSet())
        for (face in faces) {
            val bytes = fontSources.file(face["file"] as String).asFile.readBytes()
            val digest = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
            require(digest == face["sha256"]) { "Font hash mismatch: ${face["file"]}" }
        }
    }
}
compose.resources {
    packageOfResClass = "vink.ui.preview.resources"
    customDirectory("commonMain", prepareDiagnosticFonts.map { diagnosticFonts.get() })
}

// One provenance owner: #258's exact Web assets. No second checked-in image set or manifest.
val emptyAssetDir = rootProject.layout.projectDirectory.dir("../../../apps/vink-web/assets/empty")
val emptySourceDir = layout.buildDirectory.dir("generated/empty-artwork")
val generateEmptyArtwork by tasks.registering {
    inputs.files(emptyAssetDir.asFileTree.matching { include("*.webp", "asset-manifest.json") })
    outputs.dir(emptySourceDir)
    doLast {
        val manifest = JsonSlurper().parse(emptyAssetDir.file("asset-manifest.json").asFile) as Map<*, *>
        val assets = manifest["runtime_assets"] as List<*>
        require(assets.map { (it as Map<*, *>)["id"] }.toSet() == setOf("no-results", "no-public-works", "first-draft"))
        val entries = assets.map { raw ->
            val asset = raw as Map<*, *>
            val id = asset["id"] as String
            require(asset["width"] == 512 && asset["height"] == 427 && asset["alpha"] == true)
            val bytes = emptyAssetDir.file("vink-empty-$id.webp").asFile.readBytes()
            // Same inclusive 30 KiB gate as apps/vink-web/assets/empty/verify.mjs (xtask build/quick).
            require(bytes.size == asset["bytes"] && bytes.size <= 30 * 1024)
            val sha = MessageDigest.getInstance("SHA-256").digest(bytes).joinToString("") { "%02x".format(it) }
            require(sha == asset["sha256"]) { "Empty artwork hash mismatch: $id" }
            "        \"$id\" -> \"${Base64.getEncoder().encodeToString(bytes)}\""
        }
        val output = emptySourceDir.get().file("vink/ui/preview/EmptyArtworkBytes.kt").asFile
        output.parentFile.mkdirs()
        output.writeText("package vink.ui.preview\n\n// Generated from the canonical #258 assets; do not edit.\ninternal fun emptyArtworkBase64(id: String): String = when (id) {\n" + entries.joinToString("\n") + "\n        else -> error(\"Unknown empty artwork\")\n}\n")
    }
}

val nativeTargets = providers.gradleProperty("vink.ui.nativeTargets").orNull == "true"
if (nativeTargets) apply(plugin = "com.android.kotlin.multiplatform.library")
kotlin {
    jvm("desktop") { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
    if (nativeTargets) {
        targets.named<KotlinMultiplatformAndroidLibraryTarget>("android") {
            namespace = "vink.ui.diagnostics"
            compileSdk {
                version = release(libs.versions.android.compile.get().toInt()) {
                    minorApiLevel = libs.versions.android.minor.get().toInt()
                }
            }
            minSdk = libs.versions.android.min.get().toInt()
            // commonTest decodes real WebP pixels with ImageDecoder or BitmapFactory.
            withDeviceTestBuilder { sourceSetTreeName = "test" }.configure {
                instrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
            }
            androidResources.enable = true
            compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
        }
        listOf(iosArm64(), iosSimulatorArm64()).forEach { target ->
            target.binaries.framework {
                baseName = "VinkDiagnostics"
                isStatic = true
            }
        }
    }
    applyDefaultHierarchyTemplate()
    sourceSets {
        commonMain { kotlin.srcDir(files(emptySourceDir).builtBy(generateEmptyArtwork)) }
        commonMain.dependencies {
            implementation(libs.compose.resources)
            api(project(":ui"))
            api(project(":patterns"))
            implementation(libs.coroutines.core)
        }
        commonTest.dependencies { implementation(kotlin("test")) }
        val skiaMain by creating { dependsOn(commonMain.get()) }
        if (nativeTargets) {
            named("iosMain") { dependsOn(skiaMain) }
            named("androidDeviceTest") {
                dependencies { implementation(libs.androidx.test.runner) }
            }
        }
        val desktopMain by getting {
            dependsOn(skiaMain)
            dependencies { implementation(compose.desktop.currentOs) }
        }
    }
}
