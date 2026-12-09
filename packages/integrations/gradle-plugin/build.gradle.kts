plugins {
    `java-gradle-plugin`
    `kotlin-dsl`
}

group = "dev.simrack"
version = "0.1.0"

repositories {
    mavenCentral()
}

gradlePlugin {
    plugins {
        create("simrack") {
            id = "dev.simrack"
            implementationClass = "dev.simrack.SimRackPlugin"
        }
    }
}
