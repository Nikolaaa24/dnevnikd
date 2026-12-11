# App-specific R8 rules for the release build. Tauri and wry add their own
# (proguard-tauri.pro, generated/proguard-wry.pro); this file covers our own classes that
# are only reached by name, which R8 would otherwise rename or strip as unused.

# window.DnevnikdAndroid: methods are called from JavaScript by name
-keepclassmembers class org.dnevnikd.app.AndroidBridge {
    @android.webkit.JavascriptInterface public <methods>;
}
-keepattributes JavascriptInterface

# Rust JNI entry point: Java_org_dnevnikd_app_Native_checkGrades
-keep class org.dnevnikd.app.Native {
    native <methods>;
}

# Keep line numbers so release crash logs are readable
-keepattributes SourceFile,LineNumberTable
