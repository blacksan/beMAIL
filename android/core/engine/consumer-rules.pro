# JNA finds the engine's functions and callbacks by reflection.
-keep class com.sun.jna.** { *; }
-keep class * implements com.sun.jna.** { *; }
-keepclassmembers class * extends com.sun.jna.Structure { *; }
-keep class com.bemail.core.engine.ffi.** { *; }
-dontwarn java.awt.**

# Called from Rust, by name.
-keep class com.bemail.core.engine.NativeTls { *; }
-keep, includedescriptorclasses class org.rustls.platformverifier.** { *; }
