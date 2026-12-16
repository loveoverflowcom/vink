// Plugin versions for every module. AGP is only put on the build classpath here; `:ui` applies
// it when `-Pvink.ui.nativeTargets=true`, so the JVM preview needs no Android SDK or Xcode.
plugins {
    alias(libs.plugins.kotlin.multiplatform) apply false
    alias(libs.plugins.kotlin.android) apply false
    alias(libs.plugins.compose.compiler) apply false
    alias(libs.plugins.compose.multiplatform) apply false
    alias(libs.plugins.android.library) apply false
    alias(libs.plugins.android.application) apply false
}
