pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // rustls-platform-verifier's Android part, which is not on Maven Central. See maven/README.md.
        maven {
            url = uri("maven")
            content { includeGroup("org.rustls") }
        }
    }
}
rootProject.name = "beMAIL"
include(
    ":app",
    ":core:designsystem", ":core:model", ":core:data", ":core:testing", ":core:datastore", ":core:engine", ":core:ui",
    ":feature:inbox", ":feature:message", ":feature:compose", ":feature:accounts", ":feature:settings", ":feature:transfer", ":feature:calendar",
)
