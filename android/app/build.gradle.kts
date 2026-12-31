import groovy.json.JsonOutput
import groovy.json.JsonSlurper

plugins { id("com.android.application") }

/** Takes from data/settings.json what works on Android, with the phone's words from settings-android.json laid over it. */
abstract class PhoneSettings : DefaultTask() {
    @get:InputFile abstract val shared: RegularFileProperty
    @get:InputFile abstract val phone: RegularFileProperty
    @get:OutputDirectory abstract val out: DirectoryProperty

    @Suppress("UNCHECKED_CAST")
    @TaskAction fun run() {
        fun read(f: File) = JsonSlurper().parse(f, "UTF-8") as Map<String, Any?>
        val all = read(shared.get().asFile)
        val mine = read(phone.get().asFile)
        fun pick(part: String): List<Map<String, Any?>> {
            val known = (all[part] as List<Map<String, Any?>>).associateBy { it["id"] }
            return (mine[part] as List<Map<String, Any?>>).map {
                val id = it["id"]
                (known[id] ?: throw GradleException("$id is not in data/settings.json")) + it
            }
        }
        val items = pick("items").map { item -> item.filterKeys { it in setOf("id", "group", "title", "detail", "more") } }
        out.get().file("settings.json").asFile.writeText(JsonOutput.toJson(mapOf("groups" to pick("groups"), "items" to items)))
    }
}

val phoneSettings = tasks.register<PhoneSettings>("phoneSettings") {
    shared = rootProject.file("../data/settings.json")
    phone = file("settings-android.json")
    out = layout.buildDirectory.dir("generated/phoneSettings")
}

android {
    namespace = "app.drift.browser"
    compileSdk { version = release(36) { minorApiLevel = 1 } }
    defaultConfig {
        applicationId = "app.drift.browser"
        minSdk = 29
        targetSdk = 36
        versionCode = 5
        versionName = "3.0.1"
    }
    buildFeatures { buildConfig = true }
    flavorDimensions += "kind"
    productFlavors {
        create("drift") { buildConfigField("boolean", "FORTRESS", "false") }
        // Its own app beside Drift: private tabs only, no scripts until allowed, nothing kept.
        create("fortress") {
            applicationId = "app.drift.fortress"
            versionCode = 1
            versionName = "1.0.0"
            buildConfigField("boolean", "FORTRESS", "true")
        }
    }
}

/** The script that answers for the phone, shared with the computers' versions. */
abstract class Shield : DefaultTask() {
    @get:InputFile abstract val from: RegularFileProperty
    @get:OutputDirectory abstract val out: DirectoryProperty
    @TaskAction fun run() { from.get().asFile.copyTo(out.get().file("fortress.js").asFile, true) }
}
val shield = tasks.register<Shield>("shield") {
    from = rootProject.file("../data/fortress.js")
    out = layout.buildDirectory.dir("generated/shield")
}

androidComponents {
    onVariants(selector().withFlavor("kind" to "fortress")) { it.sources.assets?.addGeneratedSourceDirectory(shield, Shield::out) }
    onVariants { it.sources.assets?.addGeneratedSourceDirectory(phoneSettings, PhoneSettings::out) }
}

tasks.withType<Test>().configureEach {
    dependsOn(phoneSettings)
    systemProperty("drift.settings", layout.buildDirectory.file("generated/phoneSettings/settings.json").get().asFile.path)
    systemProperty("drift.assets", file("src/main/assets").path)
}

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    testImplementation("junit:junit:4.13.2")
    // Android's own org.json is only a stub outside a phone.
    testImplementation("org.json:json:20240303")
}
