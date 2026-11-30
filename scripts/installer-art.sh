#!/bin/sh
# Makes the desktop icons and the Windows installer art from the launcher icon of the phone app.
# Output: desktop-tauri/icons/icon.ico and icon.png (the launcher on its black rounded square),
# packaging/windows/wizard-*.bmp and small-*.bmp (Inno Setup, at 100 % and 200 % scale).
# Needs python3, rsvg-convert and ImageMagick. Run it again after a change of ic_launcher_foreground.xml.
set -eu
cd "$(dirname "$0")/.."
t=$(mktemp -d)
trap 'rm -rf "$t"' EXIT
python3 - "$t" <<'PY'
import re, sys
t = sys.argv[1]
x = re.sub(r'<!--.*?-->', '', open('app/src/main/res/drawable/ic_launcher_foreground.xml').read(), flags=re.S)
groups = re.findall(r'<group android:scaleX="([\d.]+)" android:scaleY="[\d.]+" android:translateX="([\d.]+)" '
                    r'android:translateY="([\d.]+)">\s*<path[^>]*pathData="([^"]+)"', x)
assert len(groups) == 2, "the launcher foreground has changed its structure: update this script"
body = ''.join(f'<g transform="translate({tx} {ty}) scale({s})"><path fill="#FFFFFF" fill-rule="evenodd" d="{d}"/></g>'
               for s, tx, ty, d in groups)
buds = f'<g transform="translate(54 54) scale(1.4) translate(-54 -54)">{body}</g>'
square = '<rect x="18" y="18" width="72" height="72" rx="16" fill="#000000"/>'
open(f'{t}/icon.svg', 'w').write(f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="18 18 72 72">{square}{buds}</svg>')
open(f'{t}/wizard.svg', 'w').write('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 164 314"><rect width="164" height="314"/>'
                                   f'<g transform="translate(82 140) scale(1.6) translate(-54 -54)">{buds}</g></svg>')
PY
for n in 16 24 32 48 64 256; do rsvg-convert -w $n -h $n "$t/icon.svg" -o "$t/$n.png"; done
convert "$t/16.png" "$t/24.png" "$t/32.png" "$t/48.png" "$t/64.png" "$t/256.png" desktop-tauri/icons/icon.ico
cp "$t/256.png" desktop-tauri/icons/icon.png
for z in 1 2; do
  rsvg-convert -w $((164 * z)) -h $((314 * z)) "$t/wizard.svg" | convert - -background black -flatten BMP3:packaging/windows/wizard-${z}00.bmp
  rsvg-convert -w $((55 * z)) -h $((55 * z)) "$t/icon.svg" | convert - -background white -flatten BMP3:packaging/windows/small-${z}00.bmp
done
