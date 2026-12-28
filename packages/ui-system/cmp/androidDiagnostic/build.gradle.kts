plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "vink.ui.diagnostic"
    compileSdk {
        version = release(libs.versions.android.compile.get().toInt()) {
            minorApiLevel = libs.versions.android.minor.get().toInt()
        }
    }
    defaultConfig {
        applicationId = "com.vietink.ui.diagnostic"
        minSdk = libs.versions.android.min.get().toInt()
        targetSdk = 36
        versionCode = 1
        versionName = "0.1.0-diagnostic"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }
    // Diagnostic debug host only; no signed release or production distribution.
    buildTypes { release { isMinifyEnabled = false } }
    buildFeatures { compose = true }
    // Launcher icon and splash shared with the product app (#1062).
    sourceSets.getByName("main").res.directories.add("../launch/android/res")
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}
androidComponents {
    beforeVariants(selector().withBuildType("release")) { it.enable = false }
}

dependencies {
    implementation(project(":diagnostics"))
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.core.splashscreen)
    androidTestImplementation(libs.androidx.compose.ui.test.junit4)
    androidTestImplementation("androidx.test.ext:junit:1.3.0")
    androidTestImplementation("androidx.test:runner:1.7.0")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.7.0")
}
