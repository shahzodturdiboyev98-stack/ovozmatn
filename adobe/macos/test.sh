#!/bin/bash
# O'rnatgichni haqiqiy Mac'da sinaydi: o'rnatish, imzo, dvigatel.  ./test.sh <pkg>
set -euxo pipefail
sw_vers; uname -m
D="/Library/Application Support/Adobe/CEP/extensions/uz.ovozmatn.premiere"
sudo mkdir -p "$D"; sudo touch "$D/eski-fayl.txt"
sudo installer -pkg "$1" -target /
if [ -e "$D/eski-fayl.txt" ]; then echo "eski nusxa tozalanmadi"; exit 1; fi
ls -lR "$D" | head -60
E="$D/bin/ovozmatn-engine"
lipo -archs "$E"; codesign --verify --verbose=2 "$E"; xattr -r "$D"
if [ -f zxpsign.path ]; then "$(cat zxpsign.path)" -verify "$D"; fi
T=$(mktemp -d)
afconvert -f AIFF -d BEI16@48000 packaging/macos/sinov.m4a "$T/a.aif"     # After Effects shunday fayl beradi
afconvert -f WAVE -d LEI16@48000 packaging/macos/sinov.m4a "$T/a.wav"     # Premiere shunday fayl beradi
for x in aif wav; do
  "$E" "$T/a.$x" --out "$T/$x.json" --script latin | tail -2
  grep -qi kompyuter "$T/$x.json"
done
head -c 400 "$T/aif.json"; echo
echo "SINOV O'TDI"
