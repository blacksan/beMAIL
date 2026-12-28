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
    }
}
rootProject.name = "beMAIL"
include(
    ":app",
    ":core:designsystem", ":core:model", ":core:data", ":core:datastore", ":core:ui",
    ":feature:inbox", ":feature:message", ":feature:compose", ":feature:accounts", ":feature:settings",
)
