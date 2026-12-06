# Sovereign WhatsApp Client ProGuard / R8 Rules

# Preserve JNI boundary methods
-keepclasseswithmembernames class * {
    native <methods>;
}

-keep class org.sovereign.wa.service.NativeBridge {
    *;
}

# Strip debug and host trace metadata
-renamesourcefileattribute SourceFile
-keepattributes SourceFile,LineNumberTable
-assumenosideeffects class android.util.Log {
    public static boolean isLoggable(java.lang.String, int);
    public static int v(...);
    public static int d(...);
}

# Jetpack Compose optimizations
-keep class androidx.compose.material3.** { *; }
