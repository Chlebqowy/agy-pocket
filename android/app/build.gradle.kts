plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.agypocket.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.agypocket.app"
        minSdk = 26
        targetSdk = 35
        versionCode = 13
        versionName = "1.2.0"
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
}

dependencies {
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.webkit:webkit:1.12.1")
    // EguiActivity. Must match android-activity 0.6.1 (via eframe 0.37 / winit 0.30): 4.4.0,
    // and never enable its prefab C++ glue (android-activity brings its own).
    implementation("androidx.games:games-activity:4.4.0")
}
