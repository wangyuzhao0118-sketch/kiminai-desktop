#!/bin/bash
# 编译正式版并打包成“基米奈.app”
set -euo pipefail
cd "$(dirname "$0")"
export RUSTFLAGS="--remap-path-prefix=$HOME=/build --remap-path-prefix=/Volumes=/build"
export CARGO_PROFILE_RELEASE_STRIP=symbols
if [ "$(uname -m)" != arm64 ]; then
    echo "请在 Apple 芯片的 Mac 上用原生终端构建。" >&2
    exit 1
fi
/usr/bin/python3 -B scripts/resources.py
/usr/bin/python3 -B scripts/study.py
nice -n 15 cargo build --release --locked
TMP="$(mktemp -d target/bundle.XXXXXXXX)"
trap 'rm -rf "$TMP"' EXIT
A="$TMP/基米奈.app"
mkdir -p "$A/Contents/MacOS" "$A/Contents/Resources"
/usr/bin/python3 -B scripts/resources.py --stage "$A/Contents/Resources"
swiftc -target arm64-apple-macosx13.0 -O Setup.swift -o "$A/Contents/MacOS/KimiSetup"
codesign -f -s - "$A/Contents/MacOS/KimiSetup"
clang -mmacosx-version-min=13.0 -fobjc-arc -O2 -c Sound.m -o target/sound.o
swiftc -target arm64-apple-macosx13.0 -O Study.swift target/sound.o -framework AVFoundation -o "$A/Contents/MacOS/KimiStudy"
swiftc -target arm64-apple-macosx13.0 -O Speak.swift -o "$A/Contents/MacOS/KimiVoice"
codesign -f -s - "$A/Contents/MacOS/KimiStudy" "$A/Contents/MacOS/KimiVoice"
cp "${CARGO_TARGET_DIR:-target}/release/kiminai-desktop" "$A/Contents/MacOS/"
V=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$A/Contents/Info.plist" <<P
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleName</key><string>基米奈</string>
<key>CFBundleDisplayName</key><string>基米奈</string>
<key>CFBundleIdentifier</key><string>app.kiminai.desktop</string>
<key>CFBundleExecutable</key><string>kiminai-desktop</string>
<key>CFBundleIconFile</key><string>AppIcon</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>$V</string>
<key>CFBundleVersion</key><string>100</string>
<key>CFBundleDevelopmentRegion</key><string>zh-Hans</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>13.0</string>
</dict></plist>
P
codesign --force --sign - "$A"
codesign --verify --deep --strict "$A"
if [ -e "target/基米奈.app" ]; then
    mv "target/基米奈.app" "$TMP/previous.app"
fi
mv "$A" target/
du -sh "target/基米奈.app"
