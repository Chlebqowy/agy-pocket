plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

/** Generated assets dir for the native flavor (fonts shared with the Rust UI). */
val orbitFontAssets: File = layout.buildDirectory.dir("generated/orbit-font-assets").get().asFile

android {
    namespace = "com.agypocket.app"
    compileSdk = 35

    defaultConfig {
        minSdk = 26
        targetSdk = 35
        versionCode = 210
        versionName = "2.1.0"
    }

    // Two apps from one project (PLAN-egui-android.md): "web" = Orbit, the WebView app
    // (com.agypocket.app, id kept so updates install in place); "native" = Orbit Native, the
    // Rust-drawn UI (io.github.chlebqowy.orbit), installed next to it. Shared code/assets live in src/main.
    flavorDimensions += "ui"
    productFlavors {
        create("web") {
            dimension = "ui"
            applicationId = "com.agypocket.app"
        }
        create("native") {
            dimension = "ui"
            applicationId = "io.github.chlebqowy.orbit"
            versionCode = 220
            versionName = "2.2.0"
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }

    // Orbit Native's EditText overlays use the same fonts as the Rust UI (EguiActivity
    // interTypeface/monoTypeface): copied from android-egui/assets/fonts at build time.
    sourceSets.getByName("native").assets.srcDir(orbitFontAssets)
}

val copyOrbitFonts by tasks.registering(Copy::class) {
    from("../../android-egui/assets/fonts") {
        include("Inter-Regular.ttf", "JetBrainsMono-Regular.ttf")
    }
    into(orbitFontAssets.resolve("fonts"))
}
tasks.named("preBuild") { dependsOn(copyOrbitFonts) }

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.webkit:webkit:1.12.1")
    // EguiActivity (native flavor). Must match android-activity 0.6.1 (via eframe 0.37 /
    // winit 0.30): 4.4.0, and never enable its prefab C++ glue (android-activity brings its own).
    "nativeImplementation"("androidx.games:games-activity:4.4.0")
}
