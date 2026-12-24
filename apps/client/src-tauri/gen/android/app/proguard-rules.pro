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

# ML Kit discovers its component registrars from AndroidManifest metadata and
# instantiates them by reflection. R8 keeps the classes referenced by the
# manifest but can remove their no-argument constructors, leaving ML Kit's
# component map without SharedPrefManager. The first camera frame then crashes
# in InputImage.fromMediaImage with a NullPointerException. Keep the no-arg
# constructors of every ComponentRegistrar (ML Kit common/vision/vision-barcode).
-keep class * implements com.google.firebase.components.ComponentRegistrar {
  <init>();
}
