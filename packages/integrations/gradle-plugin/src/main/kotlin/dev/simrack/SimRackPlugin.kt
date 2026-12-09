package dev.simrack

import java.io.ByteArrayOutputStream
import javax.inject.Inject
import org.gradle.api.DefaultTask
import org.gradle.api.GradleException
import org.gradle.api.Plugin
import org.gradle.api.Project
import org.gradle.api.provider.Property
import org.gradle.api.tasks.Input
import org.gradle.api.tasks.TaskAction
import org.gradle.kotlin.dsl.register
import org.gradle.process.ExecOperations

/** Configuration for the `simrack` Gradle plugin. */
abstract class SimRackExtension {
    /** The SimRack executable, or just `simrack` on PATH. */
    abstract val executable: Property<String>

    /** Device selector passed to `simrack boot` by simrackBootAndroid. */
    abstract val androidDevice: Property<String>

    /** Device selector passed to `simrack boot` by simrackBootIos. */
    abstract val iosDevice: Property<String>
}

/** Registers `simrackBootAndroid` and `simrackBootIos` tasks. */
class SimRackPlugin : Plugin<Project> {
    override fun apply(project: Project) {
        val extension = project.extensions.create("simrack", SimRackExtension::class.java)
        extension.executable.convention("simrack")

        project.tasks.register<SimRackBootTask>("simrackBootAndroid").configure {
            group = "simrack"
            description = "Boot the configured Android emulator with SimRack."
            platform.set("android")
            binary.set(extension.executable)
            device.set(extension.androidDevice)
        }

        project.tasks.register<SimRackBootTask>("simrackBootIos").configure {
            group = "simrack"
            description = "Boot the configured iOS simulator with SimRack."
            platform.set("ios")
            binary.set(extension.executable)
            device.set(extension.iosDevice)
        }
    }
}

/** Boots one simulator or emulator through `simrack boot --wait --json`. */
abstract class SimRackBootTask : DefaultTask() {
    @get:Input
    abstract val platform: Property<String>

    @get:Input
    abstract val binary: Property<String>

    @get:Input
    abstract val device: Property<String>

    @get:Inject
    abstract val execOperations: ExecOperations

    @TaskAction
    fun boot() {
        val target = device.orNull?.trim().orEmpty()
        if (target.isEmpty()) {
            throw GradleException(
                "Set simrack.${platform.get()}Device in build.gradle.kts before running simrackBoot${platform.get().replaceFirstChar { it.uppercase() }}.",
            )
        }

        val simrack = binary.get()
        val output = ByteArrayOutputStream()
        try {
            execOperations.exec {
                commandLine(simrack, "boot", target, "--wait", "--json")
                standardOutput = output
                errorOutput = output
            }
        } catch (error: Exception) {
            val detail = output.toString().trim()
            throw GradleException(
                "Could not run `$simrack boot $target --wait --json`. " +
                    "Install SimRack or set simrack.executable. ${error.message}" +
                    if (detail.isEmpty()) "" else "\n$detail",
                error,
            )
        }
        logger.lifecycle(output.toString().trim())
    }
}
