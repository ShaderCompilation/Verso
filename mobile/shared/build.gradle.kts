import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.kotlinMultiplatform)
    alias(libs.plugins.androidMultiplatformLibrary)
    alias(libs.plugins.composeMultiplatform)
    alias(libs.plugins.composeCompiler)
}

val repoRoot: File = rootProject.projectDir.parentFile
// -Pverso.rustProfile=<cargo profile> and -Pverso.abis=<abi,abi> override what
// the native builds use; scripts/android-dev.sh passes them.
val rustProfileOverride = providers.gradleProperty("verso.rustProfile").orNull
val rustAbis = (providers.gradleProperty("verso.abis").orNull ?: "arm64-v8a,x86_64").split(",")
val debugJniLibsDir = layout.buildDirectory.dir("generated/jniLibsDebug")
val releaseJniLibsDir = layout.buildDirectory.dir("generated/jniLibsRelease")
val bindingsDir = layout.buildDirectory.dir("generated/uniffi")

fun registerRustAndroid(
    name: String,
    out: Provider<Directory>,
    defaultProfile: String,
    features: List<String>,
) = tasks.register<Exec>(name) {
    group = "rust"
    description = "Builds verso-mobile with cargo-ndk for ${rustAbis.joinToString(" and ")}"
    workingDir = repoRoot
    inputs.dir(repoRoot.resolve("crates"))
    inputs.file(repoRoot.resolve("Cargo.toml"))
    inputs.file(repoRoot.resolve("Cargo.lock"))
    inputs.file(repoRoot.resolve(".cargo/config.toml"))
    outputs.dir(out)
    outputs.upToDateWhen { false }
    // An ABI left from an earlier build would be packaged with its old code.
    doFirst {
        out.get().asFile.deleteRecursively()
    }
    val args = mutableListOf("cargo", "ndk")
    for (abi in rustAbis) {
        args += listOf("-t", abi)
    }
    args += listOf(
        "-o", out.get().asFile.absolutePath,
        "build",
        "-p", "verso-mobile",
        "--lib",
        "--profile", rustProfileOverride ?: defaultProfile,
    )
    if (features.isNotEmpty()) {
        args += "--features"
        args += features.joinToString(",")
    }
    commandLine(args)
}

val buildRustAndroidDebug = registerRustAndroid(
    "buildRustAndroidDebug", debugJniLibsDir, "mobile-dev", listOf("fixture-locale"),
)
val buildRustAndroidRelease = registerRustAndroid(
    "buildRustAndroidRelease", releaseJniLibsDir, "mobile", emptyList(),
)

val generateUniffiBindings = tasks.register<Exec>("generateUniffiBindings") {
    group = "rust"
    description = "Generates Kotlin bindings for verso-mobile with UniFFI"
    workingDir = repoRoot
    inputs.dir(repoRoot.resolve("crates/verso-mobile/src"))
    inputs.file(repoRoot.resolve("crates/verso-mobile/Cargo.toml"))
    inputs.file(repoRoot.resolve("crates/verso-mobile/uniffi.toml"))
    inputs.file(repoRoot.resolve("Cargo.lock"))
    outputs.dir(bindingsDir)
    doFirst {
        bindingsDir.get().asFile.deleteRecursively()
    }
    commandLine(
        "cargo", "run",
        "-p", "verso-mobile",
        "--features", "uniffi-bindgen",
        "--bin", "uniffi-bindgen",
        "--",
        "generate", "src:verso-mobile",
        "--language", "kotlin",
        "--out-dir", bindingsDir.get().asFile.absolutePath,
        "--no-format",
    )
}

kotlin {
    android {
        namespace = "app.versoreader.shared"
        compileSdk {
            version = release(37) {
                minorApiLevel = 2
            }
        }
        minSdk = 26
        withHostTestBuilder {}.configure {
            // VersoLog also writes to logcat.
            isReturnDefaultValues = true
        }
        compilerOptions {
            jvmTarget.set(JvmTarget.JVM_11)
        }
    }
    sourceSets {
        commonMain.dependencies {
            implementation(libs.compose.runtime)
            implementation(libs.compose.foundation)
            implementation(libs.compose.material3)
            implementation(libs.compose.ui)
            implementation(libs.compose.ui.backhandler)
            api(libs.kotlinx.coroutines.core)
            implementation(libs.lifecycle.viewmodel.compose)
            api(libs.coil.compose)
        }
        commonTest.dependencies {
            implementation(kotlin("test"))
            implementation(libs.kotlinx.coroutines.test)
        }
        androidMain.dependencies {
            implementation(libs.androidx.core)
            implementation("net.java.dev.jna:jna:" + libs.versions.jna.get() + "@aar")
        }
    }
}

androidComponents {
    onVariants { variant ->
        variant.sources.kotlin?.addStaticSourceDirectory(bindingsDir.get().asFile.absolutePath)
    }
}

tasks.matching {
    (it.name.startsWith("compile") && (it.name.contains("Android") || it.name.contains("Kotlin"))) ||
        it.name == "extractAndroidMainAnnotations"
}.configureEach {
    dependsOn(generateUniffiBindings)
}
