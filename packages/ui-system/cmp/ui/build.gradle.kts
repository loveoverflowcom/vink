import com.android.build.api.dsl.KotlinMultiplatformAndroidLibraryTarget
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    kotlin("multiplatform")
    id("org.jetbrains.kotlin.plugin.compose")
    id("org.jetbrains.compose")
}

// Android and iOS targets are opt-in so a JVM-only machine builds and previews without the
// Android SDK, Xcode or a Kotlin/Native download. `cargo xtask ui-preview cmp build` passes the
// property when VINK_UI_NATIVE_TARGETS=1.
val nativeTargets = providers.gradleProperty("vink.ui.nativeTargets").orNull == "true"
if (nativeTargets) {
    apply(plugin = "com.android.kotlin.multiplatform.library")
}

kotlin {
    jvm("desktop") {
        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_17)
        }
    }
    if (nativeTargets) {
        targets.named<KotlinMultiplatformAndroidLibraryTarget>("android") {
            namespace = "vink.ui"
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
        commonMain.dependencies {
            api(libs.compose.runtime)
            api(libs.compose.foundation)
            api(libs.compose.ui)
            // Material3 1.13.0 (aligned with Jetpack M3 1.5.0). VinkTheme uses its stable Expressive APIs
            // (MotionScheme, ButtonShapes) only; experimental ones stay out (#1055).
            api(libs.compose.material3)
        }
        commonTest.dependencies {
            implementation(kotlin("test"))
        }
        if (nativeTargets) {
            named("androidMain") {
                dependencies { implementation(libs.androidx.activity.compose) }
            }
        }
        val desktopTest by getting {
            dependencies {
                implementation(compose.desktop.currentOs)
                implementation(compose.desktop.uiTestJUnit4)
            }
        }
    }
}
