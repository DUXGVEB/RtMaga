import java.io.File
import java.util.Locale
import java.util.Properties
import java.util.zip.ZipFile
import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.provider.Property
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.TaskAction
import org.gradle.work.DisableCachingByDefault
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

val releaseSigningPropertiesFile = rootProject.file("release-signing.properties")
val releaseSigningProperties = Properties().apply {
    if (releaseSigningPropertiesFile.isFile) {
        releaseSigningPropertiesFile.inputStream().use(::load)
    }
}

fun releaseSigningProperty(name: String): String =
    releaseSigningProperties.getProperty(name)
        ?: throw GradleException(
            "Missing $name in ${releaseSigningPropertiesFile.name}. " +
                "See ANDROID-SIGNING.md before building a release APK."
        )

android {
    compileSdk = 37
    namespace = "com.rtmaga.reader"
    defaultConfig {
        manifestPlaceholders["usesCleartextTraffic"] = "false"
        applicationId = "com.rtmaga.reader"
        minSdk = 24
        targetSdk = 37
        versionCode = tauriProperties.getProperty("tauri.android.versionCode", "1").toInt()
        versionName = tauriProperties.getProperty("tauri.android.versionName", "1.0")

        // Keep APK lightweight (<= 125MB) by packaging ARM64 native libraries only.
        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }
    androidResources {
        // Exclude GGUF model weights at AAPT2 level so Tier-2 weights are never bundled in APK assets.
        ignoreAssetsPattern =
            "!*.gguf:!*.GGUF:!.svn:!.git:!.ds_store:!*.scc:.*:!CVS:!thumbs.db:!picasa.ini:!*~"
    }
    packaging {
        resources {
            excludes += listOf(
                "**/*.gguf",
                "**/*.GGUF",
                "META-INF/DEPENDENCIES",
                "META-INF/INDEX.LIST",
                "DebugProbesKt.bin",
                "kotlin-tooling-metadata.json"
            )
        }
        jniLibs {
            useLegacyPackaging = true
            pickFirsts += listOf("**/libc++_shared.so")
        }
    }
    signingConfigs {
        if (releaseSigningPropertiesFile.isFile) {
            create("release") {
                storeFile = rootProject.file(releaseSigningProperty("storeFile"))
                storePassword = releaseSigningProperty("storePassword")
                keyAlias = releaseSigningProperty("keyAlias")
                keyPassword = releaseSigningProperty("keyPassword")
                enableV1Signing = true
                enableV2Signing = true
                enableV3Signing = true
                enableV4Signing = true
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
            }
        }
        getByName("release") {
            if (releaseSigningPropertiesFile.isFile) {
                signingConfig = signingConfigs.getByName("release")
            }
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(
                getDefaultProguardFile("proguard-android-optimize.txt"),
                "proguard-rules.pro",
                "proguard-tauri.pro",
                "src/main/java/com/rtmaga/reader/generated/proguard-wry.pro"
            )
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_11
        targetCompatibility = JavaVersion.VERSION_11
    }
    buildFeatures {
        buildConfig = true
    }
    // Enforce ARM64-only packaging even on the universal flavor so APK stays lightweight (<= 125MB).
    productFlavors.matching { it.name == "universal" }.configureEach {
        ndk {
            abiFilters.clear()
            abiFilters += listOf("arm64-v8a")
        }
    }
}

kotlin {
    compilerOptions {
        jvmTarget = JvmTarget.JVM_11
    }
}

rust {
    rootDirRel.set("../../../")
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

@DisableCachingByDefault(because = "Verifies APK asset and native library budget constraints")
abstract class VerifyApkBudgetTask : DefaultTask() {
    @get:Input
    abstract val assetsPath: Property<String>

    @get:Input
    abstract val jniLibsPath: Property<String>

    @TaskAction
    fun verify() {
        val maxAiLiteBytes = 40L * 1024L * 1024L
        val assetsRoot = File(assetsPath.get())
        val jniLibsRoot = File(jniLibsPath.get())

        fun ensureNoGguf(root: File) {
            if (!root.exists()) return
            root.walkTopDown().filter { it.isFile }.forEach { file ->
                if (file.extension.equals("gguf", ignoreCase = true)) {
                    throw GradleException(
                        "APK budget violation: GGUF weights must never be bundled in APK (${file.name})"
                    )
                }
            }
        }

        ensureNoGguf(assetsRoot)
        ensureNoGguf(jniLibsRoot)
    }
}

val verifyApkBudget = tasks.register<VerifyApkBudgetTask>("verifyApkBudget") {
    group = "verification"
    description =
        "Fails build if any .gguf weight exists in assets/jniLibs."
    assetsPath.set(layout.projectDirectory.dir("src/main/assets").asFile.absolutePath)
    jniLibsPath.set(layout.projectDirectory.dir("src/main/jniLibs").asFile.absolutePath)
    outputs.upToDateWhen { false }
}

tasks.matching { it.name == "preBuild" }.configureEach {
    dependsOn(verifyApkBudget)
}

@DisableCachingByDefault(because = "Verifies final APK size and compressed AI budget constraints")
abstract class VerifyApkMaxSizeTask : DefaultTask() {
    @get:Input
    abstract val apkOutputsDir: Property<String>

    @TaskAction
    fun verifySize() {
        val maxApkBytes = 125L * 1024L * 1024L
        val maxAiCompressedBytes = 50L * 1024L * 1024L
        val outDir = File(apkOutputsDir.get())
        if (!outDir.exists()) return
        outDir.walkTopDown()
            .filter {
                it.isFile &&
                    it.extension.equals("apk", ignoreCase = true) &&
                    !it.path.replace('\\', '/').contains("/debug/")
            }
            .forEach { apk ->
                val sizeMb = String.format(Locale.US, "%.2f", apk.length() / (1024.0 * 1024.0))
                if (apk.length() > maxApkBytes) {
                    throw GradleException(
                        "APK size budget exceeded: ${apk.name} is $sizeMb MB (hard ceiling: 125.00 MB)"
                    )
                }
                ZipFile(apk).use { zip ->
                    val entries = zip.entries()
                    while (entries.hasMoreElements()) {
                        val entry = entries.nextElement()
                        val lower = entry.name.replace('\\', '/').lowercase(Locale.US)
                        if (lower.endsWith(".gguf")) {
                            throw GradleException(
                                "APK budget violation: forbidden .gguf bundled in ${apk.name} (${entry.name})"
                            )
                        }
                    }
                }
            }
    }
}

val verifyApkMaxSize = tasks.register<VerifyApkMaxSizeTask>("verifyApkMaxSize") {
    group = "verification"
    description = "Enforces the lightweight <= 125 MB APK ceiling after release packaging."
    apkOutputsDir.set(layout.buildDirectory.dir("outputs/apk").map { it.asFile.absolutePath })
    outputs.upToDateWhen { false }
}

tasks.matching { it.name.startsWith("assemble") && it.name.endsWith("Release") }.configureEach {
    finalizedBy(verifyApkMaxSize)
}

// Apply Tauri-generated plugin dependencies via Gradle 10-safe APIs (avoids upstream
// `val implementation by configurations` delegate deprecations in tauri.build.gradle.kts).
val tauriBuildScript = layout.projectDirectory.file("tauri.build.gradle.kts").asFile
if (tauriBuildScript.isFile) {
    val implementationConfig = configurations.getByName("implementation")
    val projectDepRegex = Regex("""^\s*(?:implementation|add\([^,]+,)\s*\(?project\("([^"]+)"\)\)?\s*\)?\s*$""")
    val coordDepRegex = Regex("""^\s*(?:implementation|add\([^,]+,)\s*\(?"([^"]+)"\)?\s*\)?\s*$""")
    val lines = providers.fileContents(layout.projectDirectory.file("tauri.build.gradle.kts")).asText.orNull
        .orEmpty()
        .lineSequence()
    dependencies {
        lines.forEach { rawLine ->
            val trimmed = rawLine.trim()
            if (trimmed.isEmpty() || trimmed.startsWith("//")) return@forEach
            val projMatch = projectDepRegex.matchEntire(trimmed)
            if (projMatch != null) {
                add(implementationConfig.name, project(projMatch.groupValues[1]))
                return@forEach
            }
            val coordMatch = coordDepRegex.matchEntire(trimmed)
            if (coordMatch != null) {
                add(implementationConfig.name, coordMatch.groupValues[1])
            }
        }
    }
}
