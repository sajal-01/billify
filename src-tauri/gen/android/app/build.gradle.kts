import java.io.File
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

// Release signing is configured from environment variables first, then from an
// ignored keystore.properties file in the Android project root. No secrets are
// ever hardcoded. If nothing is configured the release build stays unsigned.
val keystoreProperties = Properties().apply {
    val propFile = rootProject.file("keystore.properties")
    if (propFile.exists()) {
        propFile.inputStream().use { load(it) }
    }
}

fun signingValue(envName: String, propertyName: String): String? {
    val fromEnv = System.getenv(envName)
    if (!fromEnv.isNullOrEmpty()) {
        return fromEnv
    }
    val fromProperties = keystoreProperties.getProperty(propertyName)
    if (!fromProperties.isNullOrEmpty()) {
        return fromProperties
    }
    return null
}

val releaseStoreFilePath = signingValue("BILLIFY_ANDROID_KEYSTORE_PATH", "storeFile")
val releaseStoreFile = releaseStoreFilePath?.let { rawPath ->
    val candidate = File(rawPath)
    if (candidate.isAbsolute) candidate else rootProject.file(rawPath)
}
val releaseStorePassword = signingValue("BILLIFY_ANDROID_KEYSTORE_PASSWORD", "storePassword")
val releaseKeyAlias = signingValue("BILLIFY_ANDROID_KEY_ALIAS", "keyAlias")
val releaseKeyPassword = signingValue("BILLIFY_ANDROID_KEY_PASSWORD", "keyPassword")
val hasReleaseSigning = releaseStoreFile != null &&
    releaseStoreFile.exists() &&
    releaseStorePassword != null &&
    releaseKeyAlias != null &&
    releaseKeyPassword != null

val sideload = providers.environmentVariable("GINTEE_ANDROID_DISTRIBUTION").orElse("play").map {
    require(it == "play" || it == "sideload") { "GINTEE_ANDROID_DISTRIBUTION must be play or sideload" }
    it == "sideload"
}.get()

android {
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    for (type in listOf("debug", "release")) {
        sourceSets.getByName(type) {
            if (type == "debug" || sideload) {
                jniLibs.srcDir("../../../native/litert/android/jniLibs")
                assets.srcDir("../../../native/litert/android/assets")
            }
            if (sideload) {
                manifest.srcFile("src/sideload/AndroidManifest.xml")
            }
        }
    }
    namespace = "com.tectune.gintee"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.tectune.gintee"
        minSdk = 24
        buildConfigField("boolean", "SIDELOAD_UPDATES", sideload.toString())
        buildConfigField("boolean", "ON_DEVICE_AI_ENABLED", sideload.toString())
        targetSdk = 37
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    signingConfigs {
        if (hasReleaseSigning) {
            create("release") {
                storeFile = releaseStoreFile
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }
    buildTypes {
        getByName("debug") {
            if (providers.environmentVariable("GINTEE_DEBUG_DISTRIBUTION").orNull == "1") {
                applicationIdSuffix = ".debug"
            }
            buildConfigField("boolean", "ON_DEVICE_AI_ENABLED", "true")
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
            if (hasReleaseSigning) {
                signingConfig = signingConfigs.getByName("release")
            }
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            optimization {
               enable = true
            }
            isShrinkResources = true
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
    implementation("androidx.core:core-ktx:1.15.0")
    implementation("androidx.activity:activity-ktx:1.10.1")
    implementation("com.google.android.material:material:1.12.0")
    implementation("androidx.lifecycle:lifecycle-process:2.10.0")
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = file("tauri.build.gradle.kts"))
