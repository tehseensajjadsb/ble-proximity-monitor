plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "dev.proximity.phone"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "dev.proximity.phone"
        minSdk = 26
        targetSdk = 37
        versionCode = 10
        versionName = "0.0.10-m4"
    }

    buildFeatures {
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencyLocking {
    lockAllConfigurations()
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2026.12.00")
    implementation(composeBom)
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui-tooling-preview")
    debugImplementation("androidx.compose.ui:ui-tooling")
    implementation("androidx.camera:camera-camera2:1.7.0")
    implementation("androidx.camera:camera-view:1.7.0")
    // The bundled model, so that scanning needs no download.
    implementation("com.google.mlkit:barcode-scanning:17.3.0")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.11.1")
    // A strict JSON parser that behaves the same in unit tests as on a phone, unlike org.json.
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.13.0")

    testImplementation("junit:junit:4.13.2")
    // Android's org.json is only a stub in local unit tests.
    testImplementation("org.json:json:20261213")
}

// The APK must never be able to reach the network, whatever a library asks for.
val checkOffline by tasks.registering {
    val manifest = layout.buildDirectory.file(
        "intermediates/merged_manifest/debug/processDebugMainManifest/AndroidManifest.xml",
    )
    dependsOn("processDebugMainManifest")
    doLast {
        val text = manifest.get().asFile.readText()
        val found = listOf("android.permission.INTERNET", "ACCESS_NETWORK_STATE", "datatransport.runtime")
            .filter { it in text }
        check(found.isEmpty()) { "Network access or reporting is back in the manifest: $found" }
    }
}
tasks.matching { it.name == "testDebugUnitTest" }.configureEach { dependsOn(checkOffline) }

tasks.withType<Test>().configureEach {
    // The naming test scans the whole project, so it must rerun when any of it changes.
    inputs.files(
        fileTree(rootDir) {
            exclude("**/build/**", ".gradle/**", ".kotlin/**")
        },
    ).withPropertyName("projectSources").withPathSensitivity(PathSensitivity.RELATIVE)
    systemProperty("projectDir", rootDir.absolutePath)
}
