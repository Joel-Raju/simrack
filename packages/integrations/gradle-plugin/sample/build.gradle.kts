plugins {
    base
    id("dev.simrack")
}

simrack {
    executable.set(providers.gradleProperty("simrackExecutable").orElse("simrack"))
    androidDevice.set(providers.gradleProperty("simrackAndroidDevice").orElse("Pixel_9a"))
    iosDevice.set(providers.gradleProperty("simrackIosDevice").orElse("iPhone 17 Pro"))
}
