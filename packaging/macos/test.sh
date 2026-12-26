#!/bin/bash
# Tayyor DMG'ni foydalanuvchidek o'rnatib sinaydi.  ./test.sh <dmg> <natija papkasi>
set -euxo pipefail
DMG=$1; R=$2; HERE=$(cd "$(dirname "$0")" && pwd); mkdir -p "$R"
sw_vers; uname -m
M=$(hdiutil attach -nobrowse "$DMG" | sed -n 's#.*\(/Volumes/.*\)#\1#p' | tail -1)
rm -rf /Applications/OvozMatn.app; cp -R "$M/OvozMatn.app" /Applications/; hdiutil detach "$M"
APP=/Applications/OvozMatn.app; X=$APP/Contents/MacOS
codesign --verify --deep --strict --verbose=2 $APP
for b in ovozmatn ffmpeg; do
  lipo -archs $X/$b
  otool -L $X/$b > "$R/$b.libs"
  if grep -E "/usr/local|/opt/homebrew" "$R/$b.libs"; then echo "begona kutubxona: $b"; exit 1; fi
done
otool -l $X/ovozmatn | grep -E 'minos|LC_VERSION_MIN|version 1' || true
$X/ffmpeg -hide_banner -version | head -2
# 1) nutqni matnga aylantirish
$X/ovozmatn --cli "$HERE/sinov.m4a" --out "$R/out" | tee "$R/matn.txt"
grep -qi "kompyuter" "$R/matn.txt"
ls "$R/out"
# 2) oyna ochilishi, asosiy sahifalar
for P in new dictation settings; do
  open -n --env OVOZMATN_PAGE=$P $APP; sleep 12
  pgrep -x ovozmatn
  screencapture -x "$R/$P.png" || true
  pkill -x ovozmatn || true; sleep 2
done
if ls ~/Library/Logs/DiagnosticReports 2>/dev/null | grep -i ovozmatn; then exit 1; fi
echo "SINOV O'TDI"
