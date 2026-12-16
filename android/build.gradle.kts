plugins {
    id("org.jetbrains.kotlin.android") version "2.0.20" apply false
    id("com.android.application") version "8.7.2" apply false
    id("org.jetbrains.kotlin.plugin.compose") version "2.0.20" apply false
}

// Byte-for-byte reproducible build configuration per @ghost-engineer specification
subprojects {
    tasks.withType<AbstractArchiveTask>().configureEach {
        isPreserveFileTimestamps = false
        isReproducibleFileOrder = true
    }
}
