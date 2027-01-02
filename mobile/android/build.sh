#!/usr/bin/env bash
# Run from any directory. The private key and Cargo targets live outside the APK tree.
set -euo pipefail
cd "$(dirname "$0")/../.."
app="$PWD/mobile/android"
tools="$PWD/target/android-tools"
export CARGO_TARGET_DIR="$PWD/target"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$tools/android-ndk-r28c}"
export PATH="${JAVA_HOME:?Set JAVA_HOME to JDK 17}/bin:$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin:$PATH"
bt="${BUILD_TOOLS:-$tools/android-15}"
jar="${ANDROID_JAR:-$tools/android-35/android.jar}"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=aarch64-linux-android28-clang
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="--remap-path-prefix=$PWD=/src/mecta --remap-path-prefix=$HOME=/builder"
abi=arm64-v8a
triple=aarch64-linux-android
archive="$tools/xray.zip"
digest=cbe31e398a48ea0640705323e47df2a13c56d39f9f1c7447730718bca3675daa
destination="$app/Mecta-Android-arm64.apk"
manifest_args=()
if [[ ${1:-} == --emulator ]]; then
    shift
    abi=x86_64
    triple=x86_64-linux-android
    archive="$tools/xray-amd64.zip"
    digest=810b19dfb77c1950b6c120c4a9a66e8eb7681ee171b641a8425ae51be6e52523
    destination="$tools/Mecta-emulator.apk"
    manifest_args=(--rename-manifest-package io.lumi.mecta.preview)
    export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER=x86_64-linux-android28-clang
    export CARGO_TARGET_X86_64_LINUX_ANDROID_RUSTFLAGS="$CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS"
fi
sign="${MECTA_SIGNING_DIR:-$HOME/.local/share/mecta-signing}"
test -r "$sign/mecta.p12" || { echo "Restore the original signing directory before updating." >&2; exit 1; }
mkdir -p "$tools"
out=$(mktemp -d "$tools/package.XXXXXX")
mkdir -p "$out"/{assets,classes,res/drawable-nodpi}
cp assets/fonts/Inter-Regular.ttf assets/fonts/Inter-SemiBold.ttf "$out/assets/"
read -r version code < <(python3 - <<'PY'
import tomllib
v=tomllib.load(open('mobile/android/Cargo.toml','rb'))['package']['version']
major,minor,patch=map(int,v.split('.'))
assert 0<=minor<1000 and 0<=patch<1000 and 0<=major<2100
print(v,major*1000000+minor*1000+patch)
PY
)
if ! test -f "$archive"; then
    curl -fsSL --retry 2 --proto '=https' --proto-redir '=https' \
        "https://github.com/XTLS/Xray-core/releases/download/v26.12.31/Xray-android-${abi/x86_64/amd64}.zip" -o "$archive"
fi
echo "$digest  $archive" | sha256sum -c -
unzip -p "$archive" xray > "$out/libxray.so"
{
    cat LICENSE LICENSES/THIRD-PARTY-NOTICES.md vendor/rust-glass/LICENSE-MIT
    printf '\nXray-core v26.12.31\nhttps://github.com/XTLS/Xray-core/tree/v26.12.31\n'
    unzip -p "$archive" LICENSE
} > "$out/assets/licenses.txt"
rtk cargo build --release --target "$triple" --manifest-path "$app/Cargo.toml" "$@"
cp logo.png "$out/res/drawable-nodpi/logo.png"
"$bt/aapt2" compile --dir "$out/res" -o "$out/resources.zip"
"$bt/aapt2" link -I "$jar" --manifest "$app/AndroidManifest.xml" --version-name "$version" --version-code "$code" \
    "${manifest_args[@]}" -A "$out/assets" -o "$out/base.apk" "$out/resources.zip"
javac --release 17 -encoding UTF-8 -cp "$jar" -d "$out/classes" "$app"/java/io/lumi/mecta/*.java
bash "$bt/d8" --release --min-api 28 --lib "$jar" --output "$out" "$out"/classes/io/lumi/mecta/*.class
python3 - "$out" "$abi" "$triple" <<'PY'
import sys,pathlib,zipfile
p=pathlib.Path(sys.argv[1])
with zipfile.ZipFile(p/'base.apk','a',zipfile.ZIP_DEFLATED) as a:
    a.write(p/'classes.dex','classes.dex')
    a.write(p/'libxray.so',f'lib/{sys.argv[2]}/libxray.so')
    a.write(f'target/{sys.argv[3]}/release/libmecta_android.so',f'lib/{sys.argv[2]}/libmecta_android.so')
PY
"$bt/zipalign" -f -P 16 4 "$out/base.apk" "$out/aligned.apk"
bash "$bt/apksigner" sign --ks "$sign/mecta.p12" --ks-key-alias mecta --ks-pass "file:$sign/password" \
    --v4-signing-enabled false --out "$out/signed.apk" "$out/aligned.apk"
bash "$bt/apksigner" verify --verbose --print-certs "$out/signed.apk"
"$bt/zipalign" -c -P 16 4 "$out/signed.apk"
mv "$out/signed.apk" "$destination"
sha256sum "$destination"
