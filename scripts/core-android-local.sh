#!/bin/sh
# Builds the Rust core library (core-jni) for Android arm64 on an arm64 Linux host, for a local test APK.
# Google ships no NDK host tools for arm64 Linux. This uses the system clang and lld with the NDK sysroot:
#   NDK=<unpacked android-ndk-r27c, at least toolchains/llvm/prebuilt/linux-x86_64/{sysroot,lib/clang}>
#   rustup target add aarch64-linux-android
# Output: app/src/main/jniLibs/arm64-v8a/libbuds_core_jni.so. CI builds all ABIs with cargo-ndk.
set -eu
: "${NDK:?set NDK to the unpacked NDK folder}"
root=$(cd "$(dirname "$0")/.." && pwd)
t=$NDK/toolchains/llvm/prebuilt/linux-x86_64
link=$(mktemp -d)/aarch64-android-clang
cat > "$link" <<SH
#!/bin/sh
exec clang --target=aarch64-linux-android26 --sysroot=$t/sysroot -resource-dir=$(ls -d "$t"/lib/clang/* | head -1) -fuse-ld=lld -L$(ls -d "$t"/lib/clang/*/lib/linux/aarch64 | head -1) "\$@"
SH
chmod +x "$link"
cd "$root/core-jni"
CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER=$link cargo build --release --target aarch64-linux-android
mkdir -p "$root/app/src/main/jniLibs/arm64-v8a"
cp target/aarch64-linux-android/release/libbuds_core_jni.so "$root/app/src/main/jniLibs/arm64-v8a/"
