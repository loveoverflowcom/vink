// Vink UI system — Compose Multiplatform renderer (`:ui`) and its desktop preview (`:preview`).
// The preview is an app, not a library: its sources live in `apps/vink-preview/cmp` (#552) and
// nothing in `:ui`, `:patterns` or `:diagnostics` may depend on it.
// Versions are pinned in gradle/libs.versions.toml and gradle/wrapper; see README.md for the compatibility record.
pluginManagement {
    repositories {
        gradlePluginPortal()
        mavenCentral()
        google()
    }
}

dependencyResolutionManagement {
    repositories {
        mavenCentral()
        google()
    }
}

rootProject.name = "vink-ui-cmp"
include(":ui", ":patterns", ":preview", ":diagnostics")
if (providers.gradleProperty("vink.ui.nativeTargets").orNull == "true") {
    include(":androidDiagnostic")
}

project(":preview").projectDir = file("../../../apps/vink-preview/cmp")

// The mobile product (#1054): its sources live in `apps/vink-mobile`, this build only hosts them.
// Direction: app → `:shared` → `:core`; `:shared` UI → `:patterns`/`:ui`. See its AGENTS.md.
include(":core", ":shared")
project(":core").projectDir = file("../../../apps/vink-mobile/core")
project(":shared").projectDir = file("../../../apps/vink-mobile/shared")
