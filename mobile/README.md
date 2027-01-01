# Aidle mobile

The phone app: the same UI as the desktop, talking to the daemon of another computer over the local network or Tailscale. No daemon and no business logic of its own.

1. On the computer: Settings → **Phone access**, turn on *Same Wi-Fi* and/or *Tailscale*, and show the code.
2. On the phone: open the app and scan the code (or type the address and code).

## Build the Android APK

Needs the Android SDK and NDK, JDK 17+ and `rustup target add aarch64-linux-android`.

```sh
export ANDROID_HOME=$HOME/Android/sdk NDK_HOME=$ANDROID_HOME/ndk/<version> JAVA_HOME=$(/usr/libexec/java_home)
pnpm install
pnpm tauri android build --apk --debug --target aarch64
```

The debug APK is signed with the debug key and installs directly (`adb install`). A release APK needs your own keystore.
The app allows cleartext HTTP because the local network has no TLS; away from home use Tailscale (HTTPS).
