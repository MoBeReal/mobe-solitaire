#!/usr/bin/env bash
# Builds the Android app: android/out/MoBeSolitaire.apk (64-bit ARM, Android 11 or later).
#
# GitHub runs this for every push (.github/workflows/build.yml). To run it yourself, use
# Linux, WSL or a Mac with:
#   - Rust (https://rustup.rs) and a Java JDK, 17 or later
#   - the Android SDK (a platform, 35 or later, and build-tools), with ANDROID_HOME set
#   - the Android NDK, in $ANDROID_HOME/ndk or with ANDROID_NDK_HOME set
#
# Signing: Android only installs an update signed with the same key as the installed app.
# Set KEYSTORE (a file) and KEYSTORE_PASSWORD to use your key. Without them, a temporary
# key is made: fine for trying the app, but the next build won't install over it.
# Set KEYSTORE_CERT too, to stop if the key isn't the one with that SHA-256 fingerprint.
set -euo pipefail
cd "$(dirname "$0")"

MIN_SDK=30
TARGET_SDK=35
TARGET=aarch64-linux-android
OUT=out
rm -rf "$OUT"
mkdir -p "$OUT/classes" "$OUT/apk/lib/arm64-v8a"

fail() { echo "error: $*" >&2; exit 1; }
newest() { ls -d "$@" 2>/dev/null | sort -V | tail -1; }

SDK=${ANDROID_HOME:-${ANDROID_SDK_ROOT:-}}
[ -d "$SDK" ] || fail "set ANDROID_HOME to the Android SDK's folder"
TOOLS=$(newest "$SDK"/build-tools/[0-9]*)
[ -x "$TOOLS/aapt2" ] || fail "no build-tools in $SDK"
PLATFORM=$(ls -d "$SDK"/platforms/android-* 2>/dev/null | grep -E 'android-[0-9]+$' | sort -V | tail -1 || true)
[ -f "$PLATFORM/android.jar" ] || fail "no Android platform in $SDK"
[ "${PLATFORM##*-}" -ge "$TARGET_SDK" ] || fail "needs Android platform $TARGET_SDK or later; the newest here is ${PLATFORM##*-}"
NDK=${ANDROID_NDK_LATEST_HOME:-${ANDROID_NDK_HOME:-$(newest "$SDK"/ndk/[0-9]*)}}
CLANG=$(ls "$NDK"/toolchains/llvm/prebuilt/*/bin/$TARGET$MIN_SDK-clang 2>/dev/null | head -1 || true)
[ -x "$CLANG" ] || fail "no Android NDK found"

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' ../Cargo.toml | head -1)
IFS=. read -r major minor patch <<< "$VERSION"
CODE=$((major * 10000 + minor * 100 + patch))
echo "MoBe Solitaire $VERSION ($CODE), with ${PLATFORM##*/}, build-tools ${TOOLS##*/} and NDK ${NDK##*/}"

echo "== Rust"
# "-z defs": a missing system library should stop the build, not crash the app.
rustup target add $TARGET
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CLANG" \
CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="-C link-arg=-Wl,-z,max-page-size=16384 -C link-arg=-Wl,-z,defs" \
    cargo build --release --locked --target $TARGET --target-dir target
cp target/$TARGET/release/libmobe_solitaire.so "$OUT/apk/lib/arm64-v8a/"

echo "== Java"
find java -name '*.java' > "$OUT/sources.txt"
javac -Xlint:-options --release 11 -classpath "$PLATFORM/android.jar" -d "$OUT/classes" @"$OUT/sources.txt"
find "$OUT/classes" -name '*.class' > "$OUT/classes.txt"
"$TOOLS/d8" --release --min-api $MIN_SDK --lib "$PLATFORM/android.jar" --output "$OUT/apk" @"$OUT/classes.txt"

echo "== Package"
"$TOOLS/aapt2" compile --dir res -o "$OUT/res.zip"
"$TOOLS/aapt2" link -I "$PLATFORM/android.jar" --manifest AndroidManifest.xml \
    --min-sdk-version $MIN_SDK --target-sdk-version $TARGET_SDK \
    --version-code $CODE --version-name "$VERSION" \
    -o "$OUT/unaligned.apk" "$OUT/res.zip"
(cd "$OUT/apk" && zip -q -r ../unaligned.apk classes.dex lib)
"$TOOLS/zipalign" -f 4 "$OUT/unaligned.apk" "$OUT/aligned.apk"

if [ -z "${KEYSTORE:-}" ]; then
    echo "No KEYSTORE set: signing with a temporary key."
    KEYSTORE=$OUT/temporary.keystore
    KEYSTORE_PASSWORD=temporary
    keytool -genkeypair -keystore "$KEYSTORE" -storetype PKCS12 -storepass "$KEYSTORE_PASSWORD" -alias mobe \
        -keyalg RSA -keysize 2048 -validity 10000 -dname "CN=MoBe Solitaire" 2>/dev/null
fi
export KEYSTORE_PASSWORD
"$TOOLS/apksigner" sign --ks "$KEYSTORE" --ks-pass env:KEYSTORE_PASSWORD --out "$OUT/MoBeSolitaire.apk" "$OUT/aligned.apk"
"$TOOLS/apksigner" verify --print-certs "$OUT/MoBeSolitaire.apk" | grep -i "SHA-256" | head -1
if [ -n "${KEYSTORE_CERT:-}" ]; then
    "$TOOLS/apksigner" verify --print-certs "$OUT/MoBeSolitaire.apk" | grep -i "certificate SHA-256 digest: $KEYSTORE_CERT" > /dev/null ||
        { echo "error: the app isn't signed with the key that KEYSTORE_CERT names" >&2; exit 1; }
fi
ls -l "$OUT/MoBeSolitaire.apk"
