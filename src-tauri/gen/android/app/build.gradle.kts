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
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"

        ndk {
            abiFilters += listOf("arm64-v8a")
        }
    }
    androidResources {
        ignoreAssetsPattern =
            "!*.gguf:!*.GGUF:!*.litertlm:!*.task:!*.tflite:!*.onnx:!.svn:!.git:!.ds_store:!*.scc:.*:!CVS:!thumbs.db:!picasa.ini:!*~"
    }
    packaging {
        resources {
            excludes += listOf(
                "**/*.gguf",
                "**/*.GGUF",
                "**/*.litertlm",
                "**/*.task",
                "**/*.tflite",
                "**/*.onnx",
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
        freeCompilerArgs.add("-Xskip-metadata-version-check")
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
    implementation("androidx.work:work-runtime-ktx:2.10.1")
    implementation("com.google.android.gms:play-services-mlkit-text-recognition:19.0.2")
    implementation("com.google.android.gms:play-services-mlkit-text-recognition-japanese:16.0.2")
    implementation("com.google.android.gms:play-services-mlkit-text-recognition-chinese:16.0.2")
    implementation("com.google.android.gms:play-services-mlkit-text-recognition-korean:16.0.2")
    implementation("com.google.mlkit:translate:17.0.3")
    implementation("com.google.ai.edge.litertlm:litertlm-android:0.21.0")
    implementation("com.microsoft.onnxruntime:onnxruntime-android:1.21.1")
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
        val forbiddenExts = setOf("gguf", "litertlm", "task", "tflite", "onnx", "mlmodel")
        val assetsRoot = File(assetsPath.get())
        val jniLibsRoot = File(jniLibsPath.get())

        fun ensureNoBundledModels(root: File) {
            if (!root.exists()) return
            root.walkTopDown().filter { it.isFile }.forEach { file ->
                if (file.extension.lowercase(Locale.US) in forbiddenExts) {
                    throw GradleException(
                        "APK budget violation: AI model weights must never be bundled in APK (${file.name})"
                    )
                }
            }
        }

        ensureNoBundledModels(assetsRoot)
        ensureNoBundledModels(jniLibsRoot)
    }
}

val verifyApkBudget = tasks.register<VerifyApkBudgetTask>("verifyApkBudget") {
    group = "verification"
    description =
        "Fails build if any AI model weight exists in assets/jniLibs."
    assetsPath.set(layout.projectDirectory.dir("src/main/assets").asFile.absolutePath)
    jniLibsPath.set(layout.projectDirectory.dir("src/main/jniLibs").asFile.absolutePath)
    outputs.upToDateWhen { false }
}

tasks.matching { it.name == "preBuild" }.configureEach {
    dependsOn(verifyApkBudget)
}

@DisableCachingByDefault(because = "Verifies final release APK size and zero bundled AI model constraints")
abstract class VerifyApkMaxSizeTask : DefaultTask() {
    @get:Input
    abstract val apkOutputsDir: Property<String>

    @TaskAction
    fun verifySize() {
        val maxReleaseApkBytes = 50L * 1024L * 1024L
        val forbiddenSuffixes = listOf(".gguf", ".litertlm", ".task", ".tflite", ".onnx", ".mlmodel")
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
                if (apk.length() > maxReleaseApkBytes) {
                    throw GradleException(
                        "APK size budget exceeded: ${apk.name} is $sizeMb MB (hard ceiling: 50.00 MB)"
                    )
                }
                ZipFile(apk).use { zip ->
                    val entries = zip.entries()
                    while (entries.hasMoreElements()) {
                        val entry = entries.nextElement()
                        val lower = entry.name.replace('\\', '/').lowercase(Locale.US)
                        if (forbiddenSuffixes.any { lower.endsWith(it) }) {
                            throw GradleException(
                                "APK budget violation: forbidden AI model bundled in ${apk.name} (${entry.name})"
                            )
                        }
                    }
                }
            }
    }
}

val verifyApkMaxSize = tasks.register<VerifyApkMaxSizeTask>("verifyApkMaxSize") {
    group = "verification"
    description = "Enforces the lightweight <= 50 MB release APK ceiling after release packaging."
    apkOutputsDir.set(layout.buildDirectory.dir("outputs/apk").map { it.asFile.absolutePath })
    outputs.upToDateWhen { false }
}

@DisableCachingByDefault(because = "Runs zipalign -c -v 4 and apksigner verify on release APKs")
abstract class VerifyReleaseApkIntegrityTask : DefaultTask() {
    @get:Input
    abstract val apkOutputsDir: Property<String>

    @get:Input
    abstract val sdkDirPath: Property<String>

    @get:Input
    abstract val preferredBuildTools: Property<String>

    private fun runTool(cmd: List<String>, label: String): String {
        val process = ProcessBuilder(cmd).redirectErrorStream(true).start()
        val output = process.inputStream.bufferedReader().use { it.readText() }
        val exitCode = process.waitFor()
        if (exitCode != 0) {
            throw GradleException("$label failed (exit $exitCode):\n$output")
        }
        return output
    }

    private fun resolveBuildToolsDir(): File {
        val buildToolsRoot = File(sdkDirPath.get(), "build-tools")
        val preferred = preferredBuildTools.orNull?.takeIf { it.isNotBlank() }
        val candidates = buildList {
            if (preferred != null) add(File(buildToolsRoot, preferred))
            buildToolsRoot.listFiles()
                ?.filter { it.isDirectory }
                ?.sortedByDescending { it.name }
                ?.forEach { add(it) }
        }
        return candidates.firstOrNull { dir ->
            (File(dir, "zipalign.exe").isFile || File(dir, "zipalign").isFile) &&
                (File(dir, "lib/apksigner.jar").isFile || File(dir, "apksigner.bat").isFile || File(dir, "apksigner").isFile)
        } ?: throw GradleException("Android SDK build-tools with zipalign and apksigner not found under ${buildToolsRoot.absolutePath}")
    }

    @TaskAction
    fun verifyIntegrity() {
        val outDir = File(apkOutputsDir.get())
        if (!outDir.exists()) return
        val releaseApks = outDir.walkTopDown()
            .filter {
                it.isFile &&
                    it.extension.equals("apk", ignoreCase = true) &&
                    !it.path.replace('\\', '/').contains("/debug/")
            }
            .toList()
        if (releaseApks.isEmpty()) return

        val btDir = resolveBuildToolsDir()
        val zipalignBin = File(btDir, "zipalign.exe").takeIf { it.isFile } ?: File(btDir, "zipalign")
        val apksignerJar = File(btDir, "lib/apksigner.jar").takeIf { it.isFile }
        val javaHomeBin = File(System.getProperty("java.home"), "bin")
        val javaBin = File(javaHomeBin, "java.exe").takeIf { it.isFile } ?: File(javaHomeBin, "java")

        releaseApks.forEach { apk ->
            runTool(listOf(zipalignBin.absolutePath, "-c", "-v", "4", apk.absolutePath), "zipalign -c -v 4 (${apk.name})")
            logger.lifecycle("zipalign -c -v 4 PASS: ${apk.name}")

            val signerCmd = if (apksignerJar != null) {
                listOf(javaBin.absolutePath, "-jar", apksignerJar.absolutePath, "verify", "--verbose", "--print-certs", apk.absolutePath)
            } else {
                val bat = File(btDir, "apksigner.bat").takeIf { it.isFile }
                if (bat != null) {
                    listOf("cmd", "/c", bat.absolutePath, "verify", "--verbose", "--print-certs", apk.absolutePath)
                } else {
                    listOf(File(btDir, "apksigner").absolutePath, "verify", "--verbose", "--print-certs", apk.absolutePath)
                }
            }
            val signerOut = runTool(signerCmd, "apksigner verify (${apk.name})")
            val summary = signerOut.lineSequence()
                .filter { line ->
                    line.startsWith("Verifies") ||
                        line.startsWith("Verified using") ||
                        line.contains("SHA-256 digest:")
                }
                .joinToString("\n")
            logger.lifecycle("apksigner verify PASS: ${apk.name}\n$summary")
        }
    }
}

val verifyReleaseApkIntegrity = tasks.register<VerifyReleaseApkIntegrityTask>("verifyReleaseApkIntegrity") {
    group = "verification"
    description = "Runs zipalign -c -v 4 and apksigner verify automatically after release APK assembly."
    apkOutputsDir.set(layout.buildDirectory.dir("outputs/apk").map { it.asFile.absolutePath })
    sdkDirPath.set(android.sdkDirectory.absolutePath)
    preferredBuildTools.set(android.buildToolsVersion)
    outputs.upToDateWhen { false }
}

tasks.matching { it.name.startsWith("assemble") && it.name.endsWith("Release") }.configureEach {
    finalizedBy(verifyApkMaxSize, verifyReleaseApkIntegrity)
}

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
