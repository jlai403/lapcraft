import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    id("org.jetbrains.kotlin.jvm")
    id("org.jetbrains.kotlin.plugin.serialization")
}

java {
    sourceCompatibility = JavaVersion.VERSION_17
    targetCompatibility = JavaVersion.VERSION_17
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_17)
    }
}

val bloodHostDir = layout.buildDirectory.dir("blood-host")

val buildBloodHost by tasks.registering(Exec::class) {
    val out = bloodHostDir.get().asFile
    inputs.dir(rootProject.file("../blood"))
    outputs.dir(out)
    commandLine(
        "bash",
        rootProject.file("../blood/jni/build.sh").absolutePath,
        "host",
        out.absolutePath,
    )
}

dependencies {
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.7.3")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.9.0")
    testImplementation("org.bouncycastle:bcprov-jdk18on:1.78.1")

    testImplementation("org.junit.jupiter:junit-jupiter:5.11.4")
    testRuntimeOnly("org.junit.platform:junit-platform-launcher")
}

tasks.test {
    useJUnitPlatform()
    dependsOn(buildBloodHost)
    jvmArgs("-Djava.library.path=${bloodHostDir.get().asFile.absolutePath}")
}

sourceSets {
    test {
        resources.srcDir(rootProject.file("../conformance"))
    }
}
