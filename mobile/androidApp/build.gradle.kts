import com.android.build.api.artifact.SingleArtifact
import com.android.build.api.variant.BuildConfigField
import java.io.IOException
import java.util.concurrent.TimeUnit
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
    .find(repoRoot.resolve("crates/verso-mobile/Cargo.toml").readText())?.groupValues?.get(1)
    ?: error("crates/verso-mobile/Cargo.toml has no version")

/**
 * What Android compares to tell an update from a downgrade, worked out from the version so that no release can forget
 * it: 1.2.3 is 1020399 and 1.2.3-beta.4 is 1020304. Published numbers can't go down, so don't change the rule.
 */
fun versionCodeOf(version: String): Int {
    val (major, minor, patch, beta) = Regex("""(\d+)\.(\d{1,2})\.(\d{1,2})(?:-beta\.(\d{1,2}))?""").matchEntire(version)
        ?.destructured ?: error("no versionCode rule for version '$version'")
    val last = if (beta.isEmpty()) 99 else beta.toInt()
    check(beta.isEmpty() || last < 99) { "beta $beta is too high for a versionCode" }
    return major.toInt() * 1_000_000 + minor.toInt() * 10_000 + patch.toInt() * 100 + last
}
val pinnedNdk = Regex("(?m)^ANDROID_NDK_VERSION=(\\S+)")
    .find(rootProject.projectDir.resolve("toolchain.env").readText())?.groupValues?.get(1)
    ?: error("mobile/toolchain.env has no ANDROID_NDK_VERSION")
val minifyEnabled = providers.gradleProperty("verso.minify").map { raw ->
    when (raw.lowercase()) {
        "true" -> true
        "false" -> false
        else -> error("verso.minify must be 'true' or 'false' (got '$raw')")
    }
}.getOrElse(true)

// `-Pverso.checkApp=true`: a second app, "Verso check", with data of its own, for checks and device tests on a
// phone that also holds someone's real library.
val checkApp = providers.gradleProperty("verso.checkApp").map { it.toBooleanStrict() }.getOrElse(false)

// `-Pverso.releaseVersionCode=true`: gives the optimized build the versionCode of a release too. Android refuses it over
// an installed release without one.
val releaseVersionCode =
    providers.gradleProperty("verso.releaseVersionCode").map { it.toBooleanStrict() }.getOrElse(false)

// Whether a fresh install sends crash reports until the reader chooses; F-Droid builds with `false`.
// A debug build or a check app doesn't unless asked to: its crashes are a developer's.
val defaultCrashReports = providers.gradleProperty("verso.defaultCrashReports").map { it.toBooleanStrict() }.orNull

/** The cargo profile of a release's native code; shared/build.gradle.kts has the same default. */
val nativeProfile = providers.gradleProperty("verso.rustProfile").getOrElse("mobile")

/** The ABIs in the APK, also of the libraries' native code; shared/build.gradle.kts has the same default. */
val nativeAbis = (providers.gradleProperty("verso.abis").orNull ?: "arm64-v8a,x86_64").split(",")

// Where a debug build's scenarios send their reports. A release build has no such field.
val reportUrl = providers.gradleProperty("verso.reportUrl").getOrElse("")

/** The commit, or "nogit" for a build from a source archive or without git. */
abstract class GitCommit : ValueSource<String, GitCommit.Parameters> {
    interface Parameters : ValueSourceParameters {
        val root: DirectoryProperty
    }

    override fun obtain(): String {
        val root = parameters.root.get().asFile
        // Git would look further up, and could name the commit of another repository.
        if (!root.resolve(".git").exists()) return "nogit"
        return try {
            val git = ProcessBuilder("git", "rev-parse", "--short=12", "HEAD").directory(root)
                .redirectError(ProcessBuilder.Redirect.DISCARD).start()
            val commit = git.inputStream.bufferedReader().readText().trim()
            if (git.waitFor(10, TimeUnit.SECONDS) && git.exitValue() == 0 && commit.isNotEmpty()) commit else "nogit"
        } catch (_: IOException) {
            "nogit"
        }
    }
}
val gitCommit = providers.of(GitCommit::class) { parameters.root = repoRoot }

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

    // Its llvm-strip takes the symbols out of the packaged library. When the plugin finds no NDK of
    // the version it wants, it only warns and packages the library whole.
    ndkVersion = pinnedNdk

    defaultConfig {
        applicationId = "app.versoreader"
        if (checkApp) applicationIdSuffix = ".check"
        manifestPlaceholders["appLabel"] = if (checkApp) "Verso check" else "@string/app_name"
        versionName = appVersion
        buildConfigField("boolean", "DEFAULT_CRASH_REPORTS", "${defaultCrashReports ?: !checkApp}")
        minSdk = 26
        targetSdk = 37
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        ndk {
            abiFilters += nativeAbis
        }
    }

    buildTypes {
        getByName("debug") {
            buildConfigField("boolean", "DEFAULT_CRASH_REPORTS", "${defaultCrashReports ?: false}")
            buildConfigField("String", "REPORT_URL", "\"$reportUrl\"")
        }
        getByName("release") {
            isMinifyEnabled = minifyEnabled
            isShrinkResources = minifyEnabled
            // Puts the native symbols into an app bundle, for Play's own crash reports.
            ndk.debugSymbolLevel = "FULL"
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
            )
        }
        create("optimized") {
            initWith(getByName("release"))
            isDebuggable = false
            signingConfig = signingConfigs.getByName("debug")
            matchingFallbacks += listOf("release")
        }
    }

    buildFeatures {
        compose = true
        buildConfig = true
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
        // Other builds have one only on request: with it, a phone would refuse a development build of an older commit.
        val hasVersionCode = variant.buildType == "release" || (variant.buildType == "optimized" && releaseVersionCode)
        if (hasVersionCode) variant.outputs.forEach { it.versionCode.set(versionCodeOf(appVersion)) }
        // Names the build in reports, to find its symbols: <versionCode>:<commit>.
        // Without a versionCode Gradle says -1 here and Android 0.
        val versionCode = variant.outputs.first().versionCode.orElse(0).map { maxOf(it, 0) }
        val buildIdText = versionCode.zip(gitCommit) { code, commit -> "$code:$commit" }
        val buildId = buildIdText.map { BuildConfigField("String", "\"$it\"", null) }
        variant.buildConfigFields?.put("BUILD_ID", buildId)
        // Crash reports carry addresses, and scripts/symbolicate-android.sh reads them with these files,
        // so whoever publishes a build keeps its folder. The quick native profile has no symbols to keep.
        if (variant.buildType != "debug" && nativeProfile == "mobile") {
            val type = variant.buildType!!
            val taskName = type.replaceFirstChar(Char::uppercase)
            val archive = tasks.register<Sync>("archive${taskName}Symbols") {
                group = "build"
                description = "Files the $type build's native library with symbols and R8 mapping under its build ID"
                // A colon isn't allowed in every file name.
                into(layout.buildDirectory.dir(buildIdText.map { "outputs/symbols/${it.replace(':', '-')}/$type" }))
                from(sharedJniLibsRelease) { include("*/libverso_mobile.so") }
                if (minifyEnabled) from(variant.artifacts.get(SingleArtifact.OBFUSCATION_MAPPING_FILE))
                dependsOn(":shared:buildRustAndroidRelease")
                // Only a warning says that the package has the unstripped library, with paths of this machine.
                val ndk = sdkComponents.sdkDirectory.map { it.dir("ndk/$pinnedNdk").asFile }
                doFirst { check(ndk.get().isDirectory) { "Stripping the native library needs the NDK at ${ndk.get()}" } }
            }
            tasks.matching { it.name == "assemble$taskName" || it.name == "bundle$taskName" }.configureEach { dependsOn(archive) }
        }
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
    description = "Verifies that the release and optimized APKs contain no debug scenario controls, sample fixtures, native symbols or local paths"
    dependsOn("assembleRelease", "assembleOptimized")
    doLast {
        val buildTypes = listOf("release", "optimized")
        val forbiddenDexTokens = listOf(
            "DebugScenario",
            "GalleryActivity",
            "DebugScenarioSeeder",
            "verso.debug.scenario",
            "debug-fixtures",
            "verso.debug.report_url",
            "10.0.2.2",
        )
        val requiredXmlResources = listOf(
            "backup_rules",
            "data_extraction_rules",
            "file_paths",
            "locales_config",
        )
        for (buildType in buildTypes) {
            if (minifyEnabled) {
                val resourcesLog = layout.buildDirectory.file("outputs/mapping/$buildType/resources.txt").get().asFile
                if (!resourcesLog.isFile) {
                    error("expected resource-shrinking log at $resourcesLog")
                }
                val report = resourcesLog.readText()
                for (name in requiredXmlResources) {
                    val reachable = Regex("^xml:$name:\\d+ reachable from ", RegexOption.MULTILINE)
                    if (!reachable.containsMatchIn(report)) {
                        error("$buildType APK must keep xml/$name.xml (not reachable in $resourcesLog)")
                    }
                }
            }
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
                    // See sourcePaths in shared/build.gradle.kts.
                    for (folder in listOf(System.getProperty("user.home"), repoRoot.absolutePath)) {
                        if (text.contains("$folder/")) error("$buildType ${entry.name} must not name folders of this machine ($folder)")
                    }
                    // "Continue reading" in the Spanish test locale.
                    if (text.contains("Seguir leyendo")) error("$buildType ${entry.name} must not contain the fixture locale")
                    if (text.contains("\u0000.symtab\u0000")) error("$buildType ${entry.name} must be stripped")
                    // Without them no crash report's frames can be named (see verso-mobile's build.rs).
                    if (!text.contains("\u0000${entry.name.substringAfterLast('/')}\u0000")) error("$buildType ${entry.name} must have a soname")
                    if (!text.contains(".note.gnu.build-id\u0000")) error("$buildType ${entry.name} must have a build ID")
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
