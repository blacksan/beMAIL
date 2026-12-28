plugins {
    alias(libs.plugins.android.library)
}

// The Rust engine: tools/build_native.sh builds the libraries and their Kotlin bindings into build-native/.
val native = layout.projectDirectory.dir("build-native")

android {
    namespace = "com.bemail.core.engine"
    compileSdk = 37
    defaultConfig {
        minSdk = 26
        consumerProguardFiles("consumer-rules.pro")
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    sourceSets {
        getByName("main") {
            jniLibs.directories.add(native.dir("jniLibs").asFile.path)
            kotlin.directories.add(native.dir("kotlin").asFile.path)
            assets.directories.add(native.dir("assets").asFile.path)
        }
    }
}

val checkNative by tasks.registering {
    val bindings = native.dir("kotlin").asFile
    doLast {
        check(bindings.isDirectory) { "The mail engine is not built: run android/tools/build_native.sh first" }
    }
}
tasks.named("preBuild") { dependsOn(checkNative) }

dependencies {
    api(project(":core:model"))
    api(project(":core:data"))
    api(libs.coroutines.android)
    implementation(variantOf(libs.jna) { artifactType("aar") })
    implementation(libs.rustls.platform.verifier)
    // The generated bindings mark what needs a newer Android.
    implementation(libs.core.ktx)

    testImplementation(libs.junit)
    testImplementation(libs.coroutines.test)
}
