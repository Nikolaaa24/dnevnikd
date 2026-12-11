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

# --- dnevnikd ---
# The default Android rules are not applied (build.gradle.kts lists only this folder's .pro
# files), so keep by hand what is reached by name rather than by Kotlin code:
# Rust implements Native.checkGrades as Java_org_dnevnikd_app_Native_checkGrades.
-keep class org.dnevnikd.app.Native { *; }
# window.DnevnikdAndroid: WebView looks the methods up by name and needs the annotation.
-keepattributes *Annotation*
-keepclassmembers class org.dnevnikd.app.AndroidBridge {
    @android.webkit.JavascriptInterface <methods>;
}
