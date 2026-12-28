import com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("multiplatform")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

val nativeTargets = providers.gradleProperty("vink.ui.nativeTargets").orNull == "true"
if (nativeTargets) apply(plugin = "com.android.kotlin.multiplatform.library")

kotlin {
    jvm("desktop") { compilerOptions { jvmTarget.set(JvmTarget.JVM_17) } }
    if (nativeTargets) {
        targets.named<KotlinMultiplatformAndroidLibraryTarget>("android") {
            namespace = "vink.patterns"
            compileSdk {
                version = release(libs.versions.android.compile.get().toInt()) {
                    minorApiLevel = libs.versions.android.minor.get().toInt()
                }
            }
            minSdk = libs.versions.android.min.get().toInt()
            withHostTest {}
            compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
        }
        iosArm64()
        iosSimulatorArm64()
    }
    sourceSets {
        commonMain.dependencies { api(project(":ui")) }
        commonTest.dependencies { implementation(kotlin("test")) }
    }
}
