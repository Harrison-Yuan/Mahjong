import java.util.Properties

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

// release 签名配置：
// 默认退回 Android 公共调试密钥（~/.android/debug.keystore，别名 androiddebugkey），
// 好处是 `pnpm android:apk:release` 开箱就能产出可直接安装的 release 包。
// 正式分发时把这四个环境变量指向真实密钥即可，仓库里不会出现任何凭据：
//   MAHJONG_KEYSTORE / MAHJONG_KEY_ALIAS / MAHJONG_STORE_PASSWORD / MAHJONG_KEY_PASSWORD
val releaseKeystore = System.getenv("MAHJONG_KEYSTORE")
    ?: "${System.getProperty("user.home")}/.android/debug.keystore"
val releaseKeyAlias = System.getenv("MAHJONG_KEY_ALIAS") ?: "androiddebugkey"
val releaseStorePassword = System.getenv("MAHJONG_STORE_PASSWORD") ?: "android"
val releaseKeyPassword = System.getenv("MAHJONG_KEY_PASSWORD") ?: "android"

android {
    compileSdk = 36
    namespace = "com.mahjonglab.studio"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.mahjonglab.studio"
        minSdk = 24
        targetSdk = 36
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")
    }
    signingConfigs {
        if (file(releaseKeystore).exists()) {
            create("releaseKey") {
                storeFile = file(releaseKeystore)
                storePassword = releaseStorePassword
                keyAlias = releaseKeyAlias
                keyPassword = releaseKeyPassword
            }
        }
    }
    buildTypes {
        getByName("debug") {
            manifestPlaceholders["usesCleartextTraffic"] = "true"
            isDebuggable = true
            isJniDebuggable = true
            isMinifyEnabled = false
            packaging {                jniLibs.keepDebugSymbols.add("*/arm64-v8a/*.so")
                jniLibs.keepDebugSymbols.add("*/armeabi-v7a/*.so")
                jniLibs.keepDebugSymbols.add("*/x86/*.so")
                jniLibs.keepDebugSymbols.add("*/x86_64/*.so")
            }
        }
        getByName("release") {
            isMinifyEnabled = true
            proguardFiles(
                *fileTree(".") { include("**/*.pro") }
                    .plus(getDefaultProguardFile("proguard-android-optimize.txt"))
                    .toList().toTypedArray()
            )
            if (signingConfigs.names.contains("releaseKey")) {
                signingConfig = signingConfigs.getByName("releaseKey")
            }
        }
    }
    kotlinOptions {
        jvmTarget = "1.8"
    }
    buildFeatures {
        buildConfig = true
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
    testImplementation("junit:junit:4.13.2")
    androidTestImplementation("androidx.test.ext:junit:1.1.4")
    androidTestImplementation("androidx.test.espresso:espresso-core:3.5.0")
}

apply(from = "tauri.build.gradle.kts")