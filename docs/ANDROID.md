# Android / APK (v0.1.10)

QueryForge's Android app is a Tauri mobile client. It uses the same React UI and connects to a **self-hosted QueryForge server**; the desktop sidecar cannot run inside Android.

## Install the APK

1. Download `QueryForge-*.apk` (or the generated APK name) from the GitHub release assets.
2. Allow installation from unknown sources on your Android device (the CI APK is debug-signed for sideloading; it is not a Play Store build).
3. Start `qf-server` on a machine your device can reach:

   ```bash
   cargo run -p qf-server
   # Open http://127.0.0.1:8787 on the host machine; from Android use the host LAN address.
   ```

4. Open QueryForge on Android, go to **Settings → API address**, and enter the reachable API URL, e.g.:

   ```text
   http://192.168.1.20:8787/api
   ```

   Then reload when prompted. The embedded default (`http://10.0.2.2:8787/api`) targets the host loopback from the Android emulator.

5. Put the server behind HTTPS + auth/VPN before using it outside a trusted private network. Do not expose an unauthenticated database client to the public internet.

## Build from source

Android SDK, NDK, Java 17, and the Android Rust targets are required. The release workflow does this automatically; locally:

```bash
export ANDROID_HOME=/path/to/android-sdk
export NDK_HOME=$ANDROID_HOME/ndk/<version>
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android i686-linux-android
cd apps/desktop
CI=true npm --prefix ../../frontend exec -- tauri android init --ci
cd src-tauri
VITE_QF_API_BASE=https://db.example.com/api \
QF_MOBILE_API_BASE=https://db.example.com/api \
npm --prefix ../../../frontend exec -- tauri android build --debug
```

The APK is written under `apps/desktop/src-tauri/gen/android/app/build/outputs/apk/`. For a Play Store release, configure a release keystore following `docs/SIGNING.md` and Tauri's Android signing guide.
