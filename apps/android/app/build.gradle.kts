plugins {
    alias(libs.plugins.android)
    alias(libs.plugins.compose)
}

android {
    namespace = "io.github.porchside"
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        applicationId = "io.github.porchside"
        // Android 8, because many TVs are never updated.
        minSdk = 26
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "rules.pro")
        }
    }

    // Made from apps/core by build-core.sh.
    sourceSets["main"].kotlin.directories.add("src/core/kotlin")
    sourceSets["main"].jniLibs.directories.add("src/core/libraries")
    sourceSets["main"].assets.directories.add("src/core/assets")

    lint {
        warningsAsErrors = true
        // Newer versions of the libraries come with their own update.
        disable += listOf("GradleDependency", "NewerVersionAvailable", "AndroidGradlePluginVersion", "OldTargetApi")
        // The only picture is the banner, which TVs want in this one size.
        disable += "IconMissingDensityFolder"
    }
}

// At GitHub, where nobody would read them otherwise.
kotlin {
    compilerOptions { allWarningsAsErrors = System.getenv("CI") != null }
}

dependencies {
    implementation(platform(libs.compose))
    implementation(libs.compose.ui)
    implementation(libs.compose.material)
    implementation(libs.activity)
    implementation(libs.lifecycle)
    implementation(libs.core)
    implementation(libs.exif)
    implementation(libs.exoplayer)
    implementation(libs.exoplayer.okhttp)
    implementation(libs.okhttp)
    implementation(libs.coroutines)
    implementation(libs.jna) { artifact { type = "aar" } }

    androidTestImplementation(libs.test.runner)
    androidTestImplementation(libs.test.junit)
    androidTestImplementation(libs.uiautomator)
}
