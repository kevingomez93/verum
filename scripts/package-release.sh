#!/bin/sh
# Package only the tested host CLI. Homebrew LLVM and command-line tools are external.
set -eu
cd "$(dirname "$0")/.."
test "$(uname -s)-$(uname -m)" = Darwin-arm64
cli=target/release/verum
version=$("$cli" --version | cut -d' ' -f2)
name=verum-v$version-macos-arm64
mkdir -p target/dist
dest=$PWD/target/dist
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
mkdir "$tmp/$name"
cp "$cli" README.md LANGUAGE_SPEC.md KNOWN_LIMITATIONS.md "$tmp/$name/"
cp -R docs editors "$tmp/$name/"
tar --exclude=target -cf - examples | tar -xf - -C "$tmp/$name"
binary="$tmp/$name/verum"
if otool -L "$binary" | grep -q '/opt/homebrew/opt/llvm/lib/libLLVM.dylib'; then
    install_name_tool -change /opt/homebrew/opt/llvm/lib/libLLVM.dylib /opt/homebrew/opt/llvm@20/lib/libLLVM.dylib "$binary"
    codesign --force --sign - "$binary"
fi
codesign --verify "$binary"
otool -L "$binary" >"$tmp/$name/libraries.txt"
(
    cd "$tmp/$name"
    ./verum run examples/fibonacci/main.vrm | grep -x 55
    ./verum build --release --proof examples/certificate/main.vrm -o "$tmp/demo"
    ./verum verify-certificate "$tmp/demo.vproof"
    "$tmp/demo" | grep -x '42 21'
)
(cd "$tmp" && COPYFILE_DISABLE=1 tar -czf "$dest/$name.tar.gz" "$name")
(cd "$dest" && shasum -a 256 "$name.tar.gz" > "$name.tar.gz.sha256" && shasum -a 256 -c "$name.tar.gz.sha256")
