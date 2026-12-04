#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
project="$(pwd)"
work="$(mktemp -d)"
trap 'rm -rf -- "$work"' EXIT
version="$(cat release-version)"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
[[ -z "${GITHUB_REF_NAME:-}" || "${GITHUB_REF_TYPE:-}" != tag || "$GITHUB_REF_NAME" == "v$version" ]]
for file in srez/Cargo.toml srez-setup/Cargo.toml; do
  grep -Fx "version = \"$version\"" "$file"
done
toolchain="llvm-mingw-20261202-ucrt-ubuntu-22.04-x86_64"
curl --fail --location --retry 3 "https://github.com/mstorsjo/llvm-mingw/releases/download/20261202/$toolchain.tar.xz" -o "$work/toolchain.tar.xz"
echo "a6e2251b0e80035795726afe6b8f5be7c095826ff28434188ce18c4b82f0802b  $work/toolchain.tar.xz" | sha256sum --check
tar -xJf "$work/toolchain.tar.xz" -C "$work"
source_archive="$work/ffmpeg-8.1.3.tar.xz"
curl --fail --location --retry 3 https://ffmpeg.org/releases/ffmpeg-8.1.3.tar.xz -o "$source_archive"
echo "7138d28c96d9d3e3af4ee3d8cad72741f8ffb40da90c1112235dea3ecd3178a3  $source_archive" | sha256sum --check
tar -xJf "$source_archive" -C "$work"
export PATH="$work/$toolchain/bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$work/$toolchain/bin/x86_64-w64-mingw32-clang"
export SREZ_WINDRES="$work/$toolchain/bin/x86_64-w64-mingw32-windres"
export SREZ_X86ASM=--enable-x86asm
export SREZ_BUILD_JOBS="$(nproc)"
"$project/scripts/build-ffmpeg.sh" "$work/$toolchain" "$work/ffmpeg-8.1.3" "$work/ffmpeg"
target=x86_64-pc-windows-gnullvm
rustup target add "$target"
cargo fetch --locked --manifest-path srez-setup/Cargo.toml --target "$target"
cargo build --locked --release --manifest-path srez/Cargo.toml --target "$target"
python3 srez-setup/stage.py "$work/ffmpeg/ffmpeg.exe" "$source_archive" "srez/target/$target/release/srez.exe"
./srez-setup/make-msi.sh
cargo build --locked --release --manifest-path srez-setup/Cargo.toml --target "$target"
mkdir -p dist
cp "srez-setup/target/$target/release/srez-setup.exe" "dist/SrezSetup-$version-x64.exe"
cp srez-setup/payload/srez.msi "dist/Srez-$version-x64.msi"
