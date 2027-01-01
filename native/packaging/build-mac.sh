#!/bin/bash
set -euo pipefail

# Usage: packaging/build-mac.sh [arm64|x64]. Without one it builds for this machine.
machine="$(uname -m)"
case "${1:-$machine}" in
  arm64) arch=arm64; cpu=arm64; triple=aarch64-apple-darwin ;;
  x64 | x86_64) arch=x64; cpu=x86_64; triple=x86_64-apple-darwin ;;
  *) echo "Unsupported architecture" >&2; exit 1 ;;
esac
native="$(cd "$(dirname "$0")/.." && pwd)"
cd "$native"
version="$(awk '/^\[workspace.package\]/{in_package=1; next} /^\[/{in_package=0} in_package && /^version[[:space:]]*=/{gsub(/"/, "", $3); print $3; exit}' Cargo.toml)"
test -n "$version"
target="${CARGO_TARGET_DIR:-$native/target}"
case "$target" in /*) ;; *) target="$native/$target" ;; esac
export MACOSX_DEPLOYMENT_TARGET=12.0
export DOTNET_GENERATE_ASPNET_CERTIFICATE=false
release="$target/release"
cross=()
if [[ "$cpu" != "$machine" ]]; then
  release="$target/$triple/release"
  cross=(--target "$triple")
fi
# It has no program of its own (UseAppHost is off): the same files run on the person's .NET on both architectures.
dotnet publish "$native/../tools/RequestFeed/RequestFeed.csproj" -c Release -o "$release/request-feed" --nologo
if [[ "${DAWSHA_SKIP_BUILD:-0}" != 1 ]]; then
  cargo build --release ${cross[@]+"${cross[@]}"} -p dawsha-desktop -p dawsha-supervisor -p dawsha-cli
fi
dist="$target/dist"
app="$dist/mac-$arch/Dawsha.app"
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" "$dist"
cp "$release/dawsha-native" "$release/dawsha-supervisor" "$release/dawsha" "$app/Contents/MacOS/"
cp -R "$release/request-feed" "$app/Contents/Resources/"
cp "$native/../LICENSE" "$native/../THIRD_PARTY_NOTICES.md" "$app/Contents/Resources/"
icons="$(mktemp -d "$dist/icons.XXXXXX")"
trap 'rm -rf "$icons"' EXIT
mkdir "$icons/icon.iconset"
for size in 16 32 128 256 512; do
  sips -z "$size" "$size" "$native/crates/desktop/assets/icon.png" --out "$icons/icon.iconset/icon_${size}x${size}.png" >/dev/null
  double=$((size * 2))
  sips -z "$double" "$double" "$native/crates/desktop/assets/icon.png" --out "$icons/icon.iconset/icon_${size}x${size}@2x.png" >/dev/null
done
iconutil -c icns "$icons/icon.iconset" -o "$app/Contents/Resources/icon.icns"
cat > "$app/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleExecutable</key><string>dawsha-native</string>
<key>CFBundleIdentifier</key><string>io.github.mfathy234.dawsha.native</string>
<key>CFBundleName</key><string>Dawsha</string>
<key>CFBundleIconFile</key><string>icon</string>
<key>CFBundleShortVersionString</key><string>$version</string>
<key>CFBundleVersion</key><string>$version</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>NSHighResolutionCapable</key><true/>
<key>LSMinimumSystemVersion</key><string>12.0</string>
<key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
<key>NSAppTransportSecurity</key><dict><key>NSAllowsArbitraryLoadsInWebContent</key><true/><key>NSAllowsLocalNetworking</key><true/></dict>
</dict></plist>
EOF
plutil -lint "$app/Contents/Info.plist"
identity="${DAWSHA_SIGN_IDENTITY:--}"
sign_args=(--force --sign "$identity")
if [[ "$identity" != - ]]; then sign_args+=(--options runtime --timestamp); fi
for program in dawsha dawsha-supervisor dawsha-native; do
  lipo "$app/Contents/MacOS/$program" -verify_arch "$cpu"
  codesign "${sign_args[@]}" "$app/Contents/MacOS/$program"
done
codesign "${sign_args[@]}" "$app"
codesign --verify --deep --strict "$app"
zip="$dist/Dawsha-$version-mac-$arch.zip"
rm -f "$zip"
ditto -c -k --keepParent "$app" "$zip"
hash="$(shasum -a 256 "$zip")"
printf '%s  %s' "${hash%% *}" "$(basename "$zip")" > "$zip.sha256"
