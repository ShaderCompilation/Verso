import java.util.zip.ZipFile
import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.androidApplication)
    alias(libs.plugins.composeMultiplatform)
    alias(libs.plugins.composeCompiler)
}

val sharedJniLibsDebug = project(":shared").layout.buildDirectory.dir("generated/jniLibsDebug")
val sharedJniLibsRelease = project(":shared").layout.buildDirectory.dir("generated/jniLibsRelease")
val repoRoot: File = rootProject.projectDir.parentFile
val engineAssetsDir = layout.buildDirectory.dir("generated/engineAssets")
val appVersion = Regex("(?m)^version\\s*=\\s*\"([^\"]+)\"")
    .find(repoRoot.resolve("Cargo.toml").readText())?.groupValues?.get(1) ?: "0"

// The source is committed, so this needs no network beyond what cargo already does.
val buildWordForms = tasks.register<Exec>("buildWordForms") {
    group = "build"
    description = "Builds the bundled Russian word forms (ru.vwf) with scripts/build-wordforms.sh"
    workingDir = repoRoot
    commandLine("scripts/build-wordforms.sh")
    inputs.file(repoRoot.resolve("scripts/build-wordforms.sh"))
    inputs.file(repoRoot.resolve("assets/wordforms/opencorpora/dict.opcorpora.xml.bz2"))
    inputs.file(repoRoot.resolve("assets/wordforms/ru-check.tsv"))
    inputs.dir(repoRoot.resolve("crates/verso-wordforms/src"))
    outputs.file(repoRoot.resolve("target/wordforms/ru.vwf"))
}

val stageEngineAssets = tasks.register<Sync>("stageEngineAssets") {
    group = "build"
    description = "Stages crengine's CSS and hyphenation patterns, Verso's book fonts, word forms and bundled license texts as APK assets"
    from(buildWordForms) {
        into("engine/wordforms")
    }
    from(repoRoot.resolve("third_party/crengine/cr3gui/data")) {
        include("epub.css", "html5.css", "fb2.css", "hyph/**")
        into("engine/cre")
    }
    from(repoRoot.resolve("assets/fonts")) {
        include("Literata-*.ttf")
        into("engine/fonts")
    }
    from(repoRoot.resolve("assets/fonts/Literata-LICENSE.txt")) {
        into("licenses")
    }
    val licenses = listOf(
        "LICENSE" to "Verso-LICENSE.txt",
        "NOTICE.md" to "NOTICE.txt",
        "third_party/crengine/cr3gui/COPYING" to "GPL-2.0.txt",
        "third_party/mupdf/COPYING" to "MuPDF-AGPL-3.0.txt",
        "third_party/mupdf/thirdparty/jbig2dec/COPYING" to "jbig2dec-COPYING.txt",
        "third_party/mupdf/thirdparty/openjpeg/LICENSE" to "OpenJPEG-LICENSE.txt",
        "third_party/mupdf/resources/fonts/urw/OFL.txt" to "MuPDF-URW-OFL.txt",
        "third_party/freetype/LICENSE.TXT" to "FreeType-LICENSE.txt",
        "third_party/freetype/docs/FTL.TXT" to "FreeType-FTL.txt",
        "third_party/fribidi/COPYING" to "FriBidi-LGPL-2.1.txt",
        "third_party/harfbuzz/COPYING" to "HarfBuzz-COPYING.txt",
        "third_party/libunibreak/LICENCE" to "libunibreak-LICENCE.txt",
        "third_party/zlib/LICENSE" to "zlib-LICENSE.txt",
        "third_party/libpng/LICENSE" to "libpng-LICENSE.txt",
        "third_party/libjpeg-turbo/LICENSE.md" to "libjpeg-turbo-LICENSE.md",
        "third_party/libjpeg-turbo/README.ijg" to "libjpeg-turbo-README.ijg.txt",
        "third_party/libwebp/COPYING" to "libwebp-COPYING.txt",
        "third_party/libwebp/PATENTS" to "libwebp-PATENTS.txt",
        "third_party/utf8proc/LICENSE.md" to "utf8proc-LICENSE.md",
        "third_party/xxhash/LICENSE" to "xxHash-LICENSE.txt",
        "third_party/hunspell/COPYING.MPL" to "Hunspell-MPL-1.1.txt",
        "third_party/hunspell/license.hunspell" to "Hunspell-license.txt",
        "third_party/hunspell/license.myspell" to "MySpell-license.txt",
        "assets/wordforms/WordNet-LICENSE.txt" to "WordNet-LICENSE.txt",
        "assets/wordforms/opencorpora/ATTRIBUTION.txt" to "OpenCorpora-ATTRIBUTION.txt",
        "assets/wordforms/opencorpora/LICENSE-CC-BY-SA-3.0.txt" to "OpenCorpora-LICENSE.txt",
        "crates/crengine-sys/lunasvg/LICENSE" to "LunaSVG-LICENSE.txt",
        "crates/crengine-sys/lunasvg/3rdparty/plutovg/FTL.TXT" to "plutovg-FTL.txt",
    )
    for ((source, name) in licenses) {
        from(repoRoot.resolve(source)) {
            into("licenses")
            rename { name }
        }
    }
    into(engineAssetsDir)
}

android {
    namespace = "app.versoreader"
    compileSdk {
        version = release(37) {
            minorApiLevel = 2
        }
    }

    defaultConfig {
        applicationId = "app.versoreader"
        versionName = appVersion
        minSdk = 26
        targetSdk = 37
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters += listOf("arm64-v8a", "x86_64")
        }
    }

    buildTypes {
        create("optimized") {
            initWith(getByName("release"))
            isDebuggable = false
            isMinifyEnabled = false
            isShrinkResources = false
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += listOf("release")
        }
    }

    buildFeatures {
        compose = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }

    packaging {
        resources {
            excludes += "/META-INF/{AL2.0,LGPL2.1}"
        }
    }
}

androidComponents {
    onVariants { variant ->
        val jniLibs = if (variant.buildType == "debug") sharedJniLibsDebug else sharedJniLibsRelease
        variant.sources.jniLibs?.addStaticSourceDirectory(jniLibs.get().asFile.absolutePath)
        variant.sources.assets?.addStaticSourceDirectory(engineAssetsDir.get().asFile.absolutePath)
        if (variant.buildType == "optimized") {
            variant.sources.kotlin?.addStaticSourceDirectory(
                layout.projectDirectory.dir("src/release/kotlin").asFile.absolutePath,
            )
        }
    }
}

// Lint reads the asset folder too, and a static source directory carries no task dependency.
tasks.matching {
    (it.name.startsWith("merge") && it.name.endsWith("Assets")) || it.name.contains("lint", ignoreCase = true)
}.configureEach {
    dependsOn(stageEngineAssets)
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_11)
    }
}

tasks.matching { it.name == "mergeDebugJniLibFolders" }.configureEach {
    dependsOn(":shared:buildRustAndroidDebug")
}
tasks.matching { it.name == "mergeReleaseJniLibFolders" || it.name == "mergeOptimizedJniLibFolders" }.configureEach {
    dependsOn(":shared:buildRustAndroidRelease")
}

dependencies {
    implementation(project(":shared"))
    implementation(libs.androidx.activity.compose)
    debugImplementation(libs.compose.material3)
    debugImplementation(libs.compose.foundation)
    implementation(libs.lifecycle.process)
    testImplementation(libs.junit)
    androidTestImplementation(libs.junit)
    androidTestImplementation(libs.androidx.test.core)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.test.runner)
}

tasks.register("verifyReleaseHygiene") {
    group = "verification"
    description = "Verifies that the release and optimized APKs contain no debug scenario controls or sample fixtures"
    dependsOn("assembleRelease", "assembleOptimized")
    doLast {
        val buildTypes = listOf("release", "optimized")
        val forbiddenDexTokens = listOf(
            "DebugScenario",
            "GalleryActivity",
            "DebugScenarioSeeder",
            "verso.debug.scenario",
            "debug-fixtures",
        )
        for (buildType in buildTypes) {
            val apkDir = layout.buildDirectory.dir("outputs/apk/$buildType").get().asFile
            val apk = apkDir.listFiles()?.firstOrNull { it.extension == "apk" }
                ?: error("no $buildType APK found in $apkDir")
            ZipFile(apk).use { zip ->
                val entries = zip.entries().asSequence().toList()
                val fixtureAssets = entries.map { it.name }.filter { it.startsWith("assets/debug-fixtures/") }
                if (fixtureAssets.isNotEmpty()) {
                    error("$buildType APK must not contain debug fixtures: $fixtureAssets")
                }
                for (entry in entries.filter { it.name.endsWith("/libverso_mobile.so") }) {
                    val text = zip.getInputStream(entry).use { String(it.readBytes(), Charsets.ISO_8859_1) }
                    // "Continue reading" in the Spanish test locale.
                    if (text.contains("Seguir leyendo")) error("$buildType ${entry.name} must not contain the fixture locale")
                }
                for (entry in entries.filter { it.name.endsWith(".dex") }) {
                    val bytes = zip.getInputStream(entry).use { it.readBytes() }
                    val text = String(bytes, Charsets.ISO_8859_1)
                    for (token in forbiddenDexTokens) {
                        if (text.contains(token)) {
                            error("$buildType APK DEX ${entry.name} must not contain '$token'")
                        }
                    }
                }
            }
        }
    }
}
