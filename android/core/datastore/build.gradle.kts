plugins {
    alias(libs.plugins.android.library)
}

android {
    namespace = "com.bemail.core.datastore"
    compileSdk = 37
    defaultConfig { minSdk = 26 }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

dependencies {
    implementation(project(":core:model"))
    implementation(project(":core:data"))
    implementation(libs.datastore.preferences)
    testImplementation(libs.junit)
}
