#!/usr/bin/env bash
# Open mobile/android in Android Studio and run "Mecta emulator".
set -euo pipefail
cd "$(dirname "$0")/../.."
if [[ -f target/android-env ]]; then
    source target/android-env
fi
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
adb="$sdk/platform-tools/adb"
if [[ ! -x "$adb" ]]; then
    echo 'Set ANDROID_HOME to your Android SDK.' >&2
    exit 1
fi
serial="${MECTA_EMULATOR:-$("$adb" devices | awk '/^emulator-[0-9]+[[:space:]]+device$/ {print $1; exit}')}"
if [[ ! "$serial" =~ ^emulator-[0-9]+$ ]]; then
    echo 'Start an x86_64 virtual device in Android Studio Device Manager.' >&2
    exit 1
fi
device=("$adb" -s "$serial")
if [[ "$("${device[@]}" shell getprop ro.product.cpu.abi)" != x86_64 ]]; then
    echo 'Select an x86_64 emulator.' >&2
    exit 1
fi
export CARGO_TARGET_DIR="$PWD/target"
rtk cargo test --release --manifest-path mobile/android/Cargo.toml
bash mobile/android/build.sh --emulator
"${device[@]}" install -r target/android-tools/Mecta-emulator.apk
"${device[@]}" shell am start -S -W -n io.lumi.mecta.preview/io.lumi.mecta.MainActivity
"${device[@]}" shell pidof io.lumi.mecta.preview
