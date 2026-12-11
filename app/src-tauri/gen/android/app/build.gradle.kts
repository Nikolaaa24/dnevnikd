import java.util.Properties
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("rust")
}

val tauriProperties = Properties().apply {
    val propFile = file("tauri.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

// Release signing key. Either key/keystore.properties at the repo root (key/ is gitignored):
//   storeFile=dnevnikd-release.jks      (relative to key/, or an absolute path)
//   storePassword=...
//   keyAlias=dnevnikd
//   keyPassword=...
// or the env vars DNEVNIKD_KEYSTORE, DNEVNIKD_KEYSTORE_PASSWORD, DNEVNIKD_KEY_ALIAS, DNEVNIKD_KEY_PASSWORD.
val keyDir = rootProject.file("../../../../key")
val keystoreProperties = Properties().apply {
    val propFile = keyDir.resolve("keystore.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}
fun signingValue(prop: String, env: String): String? =
    keystoreProperties.getProperty(prop)?.takeIf { it.isNotBlank() } ?: System.getenv(env)?.takeIf { it.isNotBlank() }
val releaseStoreFile = keystoreProperties.getProperty("storeFile")?.takeIf { it.isNotBlank() }?.let { keyDir.resolve(it).path }
    ?: System.getenv("DNEVNIKD_KEYSTORE")?.takeIf { it.isNotBlank() }

android {
    compileSdk = 37
    namespace = "org.dnevnikd.app"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "org.dnevnikd.app"
        minSdk = 24
        targetSdk = 37
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    signingConfigs {
        if (releaseStoreFile != null) {
            create("release") {
                storeFile = file(releaseStoreFile)
                storePassword = signingValue("storePassword", "DNEVNIKD_KEYSTORE_PASSWORD")
                keyAlias = signingValue("keyAlias", "DNEVNIKD_KEY_ALIAS")
                keyPassword = signingValue("keyPassword", "DNEVNIKD_KEY_PASSWORD")
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {
                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            // Without a key the release APK comes out unsigned (and can't be installed).
            if (releaseStoreFile != null) {
                signingConfig = signingConfigs.getByName("release")
            }
            // No R8: it stripped classes that WorkManager/Room create by reflection and the app
            // crashed on start. The APK gets a bit bigger; the stripped Rust .so is most of it anyway.
            optimization {
               enable = false
            }
            proguardFiles(
                *fileTree(".") {
                  include("**/*.pro")
                  exclude("build/**")
                }.files.toTypedArray()
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_1_8
        targetCompatibility = JavaVersion.VERSION_1_8
    }
    buildFeatures {
        buildConfig = true
    }
    // Store the Rust .so compressed in the APK (the default leaves it uncompressed for
    // in-place loading). The APK is downloaded by the updater/website, so this roughly halves it.
    packaging {
        jniLibs {
            useLegacyPackaging = true
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_1_8
    }
}

rust {
    rootDirRel = "../../../"
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("androidx.appcompat:appcompat:1.7.1")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    implementation("androidx.work:work-runtime-ktx:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))
