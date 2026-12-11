# Keep Kotlinx Serialization models for Rust Panel API
-keepattributes *Annotation*, InnerClasses
-dontnote kotlinx.serialization.AnnotationsKt
-keepclassmembers class kotlinx.serialization.json.** {
    *** Companion;
}
-keepclasseswithmembers class kotlinx.serialization.json.** {
    kotlinx.serialization.KSerializer serializer(...);
}
-keep,includedescriptorclasses class com.pocketvps.app.model.**$$serializer { *; }
-keepclassmembers class com.pocketvps.app.model.** {
    *** Companion;
}
-keepclasseswithmembers class com.pocketvps.app.model.** {
    kotlinx.serialization.KSerializer serializer(...);
}
