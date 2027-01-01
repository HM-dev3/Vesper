import java.security.MessageDigest
import java.util.Properties

plugins {
    id("com.android.application")
    id("dev.flutter.flutter-gradle-plugin")
}

val signingPropertiesFile = rootProject.file("key.properties")
val signingProperties = Properties().apply {
    if (signingPropertiesFile.isFile) {
        signingPropertiesFile.inputStream().use { load(it) }
    }
}

android {
    namespace = "com.vesper.vesper"
    compileSdk = 37
    ndkVersion = "28.2.13676358"

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
        isCoreLibraryDesugaringEnabled = true
    }

    defaultConfig {
        applicationId = "com.vesper.vesper"
        minSdk = 24
        targetSdk = flutter.targetSdkVersion
        versionCode = flutter.versionCode * 10000
        versionName = flutter.versionName
    }

    signingConfigs {
        if (signingPropertiesFile.isFile) {
            create("release") {
                storeFile = rootProject.file(signingProperties.getProperty("storeFile"))
                storePassword = signingProperties.getProperty("storePassword")
                keyAlias = signingProperties.getProperty("keyAlias")
                keyPassword = signingProperties.getProperty("keyPassword")
            }
        }
    }

    buildFeatures {
        buildConfig = true
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
            signingConfig = if (signingPropertiesFile.isFile) {
                signingConfigs.getByName("release")
            } else {
                val releaseRequested = gradle.startParameter.taskNames.any {
                    it.contains("release", ignoreCase = true)
                }
                if (releaseRequested) {
                    throw GradleException("Release build requires app/android/key.properties")
                }
                signingConfigs.getByName("debug")
            }
        }
    }

    packaging {
        jniLibs {
            useLegacyPackaging = true
            excludes += setOf("lib/x86/**")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17
    }
}

dependencies {
    coreLibraryDesugaring("com.android.tools:desugar_jdk_libs:2.1.4")
    implementation(files("libs/libbox.aar"))
    implementation("androidx.activity:activity:1.10.1")
    implementation("androidx.camera:camera-camera2:1.4.2")
    implementation("androidx.camera:camera-lifecycle:1.4.2")
    implementation("androidx.camera:camera-view:1.4.2")
    implementation("com.google.zxing:core:3.5.3")
}

flutter {
    source = "../.."
}

val rustCoreDir = file("../../../rust_core")
val rustJniLibs = file("src/main/jniLibs")
val libboxAar = file("libs/libbox.aar")
val libboxProvenance = file("libs/libbox.aar.sha256")
val libboxExpectedHash = libboxProvenance.takeIf { it.isFile }
    ?.readText()
    ?.removePrefix("﻿")
    ?.lineSequence()
    ?.firstOrNull()
    ?.trim()
    ?.split(Regex("\\s+"))
    ?.firstOrNull()
    ?.lowercase()

val verifyLibbox = tasks.register("verifyLibbox") {
    description = "Verifies the pinned arm64 libbox.aar before packaging"
    doLast {
        if (!libboxAar.isFile) {
            throw GradleException(
                "libbox.aar is missing. Run app/tool/build_libbox_android.ps1 (Windows) or .sh first."
            )
        }
        if (libboxExpectedHash.isNullOrBlank()) {
            throw GradleException("libbox.aar.sha256 is missing its pinned SHA-256.")
        }
        val digest = MessageDigest.getInstance("SHA-256")
        libboxAar.inputStream().use { stream ->
            val buffer = ByteArray(1 shl 20)
            while (true) {
                val read = stream.read(buffer)
                if (read <= 0) break
                digest.update(buffer, 0, read)
            }
        }
        val actual = digest.digest().joinToString("") { "%02x".format(it) }
        if (actual != libboxExpectedHash) {
            throw GradleException(
                "libbox.aar SHA-256 mismatch: expected $libboxExpectedHash, got $actual"
            )
        }
    }
}

val buildRustCore = tasks.register<Exec>("buildRustCore") {
    group = "build"
    description = "Cross-compiles vpn_core for Android arm64, armv7 and x86_64 with cargo-ndk"
    workingDir = rustCoreDir
    doFirst {
        val probe = ProcessBuilder("cargo", "ndk", "--version")
            .redirectErrorStream(true)
            .redirectOutput(ProcessBuilder.Redirect.DISCARD)
            .start()
        if (probe.waitFor() != 0) {
            throw GradleException(
                "cargo-ndk is required for the Vesper Rust core. Install it with `cargo install cargo-ndk`."
            )
        }
        listOf("arm64-v8a", "armeabi-v7a", "x86", "x86_64").forEach { abi ->
            file("$rustJniLibs/$abi").deleteRecursively()
        }
        rustJniLibs.mkdirs()
        val releaseRequested = gradle.startParameter.taskNames.any {
            it.contains("release", ignoreCase = true)
        }
        val devUpdateOrigin = System.getenv("VESPER_DEV_UPDATE_ORIGIN")?.trim().orEmpty()
        if (devUpdateOrigin.isNotEmpty()) {
            environment("VESPER_DEV_UPDATE_ORIGIN", devUpdateOrigin)
        }
        if (releaseRequested) {
            if (!signingPropertiesFile.isFile) {
                throw GradleException("Release build requires app/android/key.properties")
            }
            val storeFile = rootProject.file(signingProperties.getProperty("storeFile"))
            val keytool = sequenceOf(
                File(System.getProperty("java.home"), "bin/keytool.exe"),
                File(System.getProperty("java.home"), "bin/keytool"),
            ).firstOrNull { it.isFile }?.absolutePath ?: "keytool"
            val process = ProcessBuilder(
                keytool, "-list", "-v",
                "-keystore", storeFile.absolutePath,
                "-storepass", signingProperties.getProperty("storePassword"),
                "-alias", signingProperties.getProperty("keyAlias"),
            ).redirectErrorStream(true).start()
            val output = process.inputStream.bufferedReader().use { it.readText() }
            process.waitFor()
            val digest = Regex("SHA256:\\s*([0-9A-Fa-f:]{95})")
                .find(output)
                ?.groupValues
                ?.get(1)
                ?.replace(":", "")
                ?.lowercase()
            if (digest == null || digest.length != 64) {
                throw GradleException(
                    "Unable to read the release certificate SHA-256 from ${storeFile.path}; refusing to build an unpinned release."
                )
            }
            environment("VESPER_REQUIRE_CERT_PIN", "1")
            environment("VESPER_ANDROID_CERT_SHA256", digest)
        }
    }
    val sdkHome = System.getenv("ANDROID_HOME")?.takeIf { it.isNotBlank() }
        ?: File(System.getProperty("user.home"), "AppData/Local/Android/Sdk").absolutePath
    val cmakeHome = File(sdkHome, "cmake/3.22.1")
    if (cmakeHome.isDirectory) {
        environment("CMAKE", File(cmakeHome, "bin/cmake.exe").absolutePath)
        environment(
            "PATH",
            File(cmakeHome, "bin").absolutePath + File.pathSeparator + (System.getenv("PATH") ?: ""),
        )
    }
    val ndkHome = File(sdkHome, "ndk/27.0.12077973")
    if (ndkHome.isDirectory) {
        environment("ANDROID_NDK_HOME", ndkHome.absolutePath)
        environment("ANDROID_NDK_ROOT", ndkHome.absolutePath)
    }
    environment("CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS", "-C link-arg=-Wl,-z,max-page-size=16384")
    environment("CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS", "-C link-arg=-Wl,-z,max-page-size=16384")
    commandLine(
        "cargo", "ndk",
        "-t", "arm64-v8a",
        "-t", "armeabi-v7a",
        "-t", "x86_64",
        "-o", rustJniLibs.absolutePath,
        "build", "--release", "--features", "ffi", "--lib",
    )
}

tasks.matching { it.name == "preBuild" }.configureEach {
    dependsOn(verifyLibbox, buildRustCore)
}
