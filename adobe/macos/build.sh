#!/bin/bash
# ./build.sh <arm64 dvigatel> <x86_64 dvigatel> <natija.pkg>   (repo ildizidan)
set -euxo pipefail
ID=uz.ovozmatn.premiere; W=$(mktemp -d); V=$(sed -n 's/.*ExtensionBundleVersion="\([^"]*\)".*/\1/p' adobe/panel/CSXS/manifest.xml)
cp -R adobe/panel "$W/stage"; mkdir -p "$W/stage/bin"
find "$W/stage" -name .DS_Store -delete; find "$W/stage" -name .gitkeep -delete
lipo -create -output "$W/stage/bin/ovozmatn-engine" "$1" "$2"
chmod 755 "$W/stage/bin/ovozmatn-engine"; codesign --force --sign - "$W/stage/bin/ovozmatn-engine"
cp LICENSE "$W/stage/LICENSE.txt"; cp installer/THIRD-PARTY.txt "$W/stage/"
npm install --prefix "$W/tools" --no-save zxp-provider@2 >/dev/null
Z=$(find "$W/tools" -path '*3.0.30/osx*' -type f -name ZXPSignCmd | head -1); chmod +x "$Z"
P=$(uuidgen)
"$Z" -selfSignedCert UZ Tashkent OvozMatn OvozMatn "$P" "$W/c.p12" -validityDays 7300
"$Z" -sign "$W/stage" "$W/p.zxp" "$W/c.p12" "$P"
mkdir -p "$W/root/$ID"; unzip -q "$W/p.zxp" -d "$W/root/$ID"
chmod 755 "$W/root/$ID/bin/ovozmatn-engine"; chmod -R a+rX "$W/root"; xattr -cr "$W/root"
"$Z" -verify "$W/root/$ID"
mkdir "$W/scripts"; cp adobe/macos/preinstall "$W/scripts/"; chmod +x "$W/scripts/preinstall"
pkgbuild --root "$W/root" --identifier $ID --version "$V" --scripts "$W/scripts" --ownership recommended \
  --install-location "/Library/Application Support/Adobe/CEP/extensions" "$W/panel.pkg"
sed "s/__VERSION__/$V/" adobe/macos/distribution.xml > "$W/d.xml"
productbuild --distribution "$W/d.xml" --package-path "$W" "$3"
echo "$Z" > zxpsign.path
