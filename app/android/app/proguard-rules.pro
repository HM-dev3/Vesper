-keep class com.vesper.vesper.MainActivity { *; }
-keep class com.vesper.vesper.VesperQrScannerActivity { *; }
-keep class com.vesper.vesper.VesperVpnService { *; }
-keep class com.vesper.vesper.VesperTileService { *; }
-keep class com.vesper.vesper.VesperKeystore { *; }
-keep class com.vesper.vesper.DnsShieldNative { *; }
-keep class com.vesper.vesper.DnsSocketProtector { *; }
-keep class com.vesper.vesper.VesperGateNative { *; }
-keep class io.vesper.libbox.** { *; }
-keep class go.** { *; }
-keep class io.flutter.** { *; }
-keepclasseswithmembers class * {
    native <methods>;
}
-keep class androidx.camera.** { *; }
-keep class com.google.zxing.** { *; }
-dontwarn com.google.android.play.core.**
-repackageclasses ''
-allowaccessmodification
