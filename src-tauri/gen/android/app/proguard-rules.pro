# Add project specific ProGuard rules here.
# You can control the set of applied configuration files using the
# proguardFiles setting in build.gradle.
#
# For more details, see
#   http://developer.android.com/guide/developing/tools/proguard.html

# If your project uses WebView with JS, uncomment the following
# and specify the fully qualified class name to the JavaScript interface
# class:
#-keepclassmembers class fqcn.of.javascript.interface.for.webview {
#   public *;
#}

# Uncomment this to preserve the line number information for
# debugging stack traces.
#-keepattributes SourceFile,LineNumberTable

# If you keep the line number information, uncomment this to
# hide the original source file name.
#-renamesourcefileattribute SourceFile

# Keep all Tauri plugin classes and @InvokeArg argument models across R8 release minification.
-keep @app.tauri.annotation.TauriPlugin class * { *; }
-keep @app.tauri.annotation.InvokeArg class * { *; }

-keep class com.rtmaga.reader.ApkInstallerPlugin { *; }
-keep class com.rtmaga.reader.InstallApkArgs { *; }
-keep class com.rtmaga.reader.DeviceEnvPlugin { *; }
-keep class com.rtmaga.reader.OrientationLockArgs { *; }
-keep class com.rtmaga.reader.ImmersiveArgs { *; }
-keep class com.rtmaga.reader.KeepScreenOnArgs { *; }
-keep class com.rtmaga.reader.LocalNotificationArgs { *; }
-keep class com.rtmaga.reader.ExportBackupSafArgs { *; }
-keep class com.rtmaga.reader.SaveImageToGalleryArgs { *; }
-keep class com.rtmaga.reader.OpenExternalUrlArgs { *; }
-keep class com.rtmaga.reader.ReadingProgressPlugin { *; }
-keep class com.rtmaga.reader.ReadingProgressPlugin$* { *; }
-keep class com.rtmaga.reader.ShowReadingProgressArgs { *; }
-keep class com.rtmaga.reader.ReadingProgressActionReceiver { *; }
-keep class com.rtmaga.reader.ReadingProgressActionReceiver$* { *; }
-keep class com.rtmaga.reader.FlexSharePlugin { *; }
-keep class com.rtmaga.reader.FlexSharePlugin$* { *; }
-keep class com.rtmaga.reader.SaveFlexMediaArgs { *; }
-keep class com.rtmaga.reader.CopyFlexMediaArgs { *; }
-keep class com.rtmaga.reader.ShareFlexMediaArgs { *; }
-keep class com.rtmaga.reader.ExtensionRuntimePlugin { *; }
-keep class com.rtmaga.reader.ExtensionRuntimePlugin$* { *; }
-keep class com.rtmaga.reader.LoadExtensionArgs { *; }
-keep class com.rtmaga.reader.InvokeExtensionArgs { *; }
-keep class com.rtmaga.reader.UnloadExtensionArgs { *; }

# Keep Android Tier 3 Offscreen WebView plugin, IPC args, and @JavascriptInterface methods.
-keepclassmembers class * {
    @android.webkit.JavascriptInterface <methods>;
}
-keep class com.rtmaga.reader.OffscreenWebViewPlugin { *; }
-keep class com.rtmaga.reader.OffscreenWebViewPlugin$* { *; }
-keep class com.rtmaga.reader.StartExtractArgs { *; }
-keep class com.rtmaga.reader.PollExtractArgs { *; }
-keep class com.rtmaga.reader.CancelExtractArgs { *; }

-keepattributes *Annotation*,Signature,InnerClasses,EnclosingMethod,SourceFile,LineNumberTable

# Keep Tauri runtime, plugin reflection bridge, and Jackson serialization used by Invoke.parseArgs.
-keep class app.tauri.** { *; }
-keep class com.fasterxml.jackson.** { *; }
-keep @androidx.annotation.Keep class * { *; }
-keepclassmembers class * {
    @androidx.annotation.Keep *;
    @app.tauri.annotation.Command *;
    @app.tauri.annotation.ActivityCallback *;
    @app.tauri.annotation.PermissionCallback *;
}

# Keep generated Tauri/Wry JNI entrypoints, activity, helpers, and app plugin nested models.
-keep class com.rtmaga.reader.MainActivity { *; }
-keep class com.rtmaga.reader.Rust { *; }
-keep class com.rtmaga.reader.Logger { *; }
-keep class com.rtmaga.reader.Logger$* { *; }
-keep class com.rtmaga.reader.PermissionHelper { *; }
-keep class com.rtmaga.reader.StorageCleaner { *; }
-keep class com.rtmaga.reader.DeviceEnvPlugin$* { *; }
-keep class com.rtmaga.reader.*Args { *; }
-keepclasseswithmembernames class * {
    native <methods>;
}

# Keep AndroidX Startup/Lifecycle.
-keep class androidx.lifecycle.ProcessLifecycleInitializer { *; }
-keep class androidx.startup.** { *; }
-dontwarn java.beans.**
