#!/usr/bin/env bash
# Regenerates every Syll app/web icon from the vector sources in assets/brand/.
# Needs Node 18+, macOS `sips`, and the auro-logo skill (pack.mjs + resvg) installed locally.
set -euo pipefail
cd "$(dirname "$0")/.."
SKILL="${AURO_LOGO_SKILL:-$HOME/.claude/skills/auro-logo}"
B=assets/brand
OUT=target/brand-pack
rm -rf "$OUT"
node "$SKILL/scripts/pack.mjs" --icon "$B/icon.svg" --full "$B/icon-full.svg" --mark "$B/mark.svg" \
  --logo "$B/logo-dark.svg" --logo "$B/logo-light.svg" --out "$OUT" >/dev/null

# 1024 px master render of the macOS tile.
node --input-type=module -e "
import { createRequire } from 'node:module';
import { readFileSync, writeFileSync } from 'node:fs';
const require = createRequire('$SKILL/scripts/');
const { Resvg } = require('@resvg/resvg-js');
const png = new Resvg(readFileSync('$B/icon.svg'), { fitTo: { mode: 'width', value: 1024 } }).render().asPng();
writeFileSync('$OUT/icon-1024.png', png);
"

cp "$OUT/icon-1024.png" app/icons/source.png
cp "$OUT/macos/icon.icns" app/icons/icon.icns
cp "$OUT/windows/icon.ico" app/icons/icon.ico
for spec in "icon.png:512" "32x32.png:32" "64x64.png:64" "128x128.png:128" "128x128@2x.png:256" \
  "Square30x30Logo.png:30" "Square44x44Logo.png:44" "Square71x71Logo.png:71" "Square89x89Logo.png:89" \
  "Square107x107Logo.png:107" "Square142x142Logo.png:142" "Square150x150Logo.png:150" \
  "Square284x284Logo.png:284" "Square310x310Logo.png:310" "StoreLogo.png:50"; do
  name="${spec%%:*}"; size="${spec##*:}"
  sips -z "$size" "$size" "$OUT/icon-1024.png" --out "app/icons/$name" >/dev/null
done

# Favicon: the white twin pills on a rounded obsidian square (visible on light and dark tabs).
D=$(sed -n 's/.* d="\([^"]*\)".*/\1/p' "$B/mark.svg")
printf '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024"><rect width="1024" height="1024" rx="230" fill="#0B0B0E"/><g transform="translate(512 512) scale(1.12) translate(-512 -512)"><path d="%s" fill="#FAFAFA"/></g></svg>\n' "$D" > site/favicon.svg
cp "$OUT/web/apple-touch-icon.png" site/apple-touch-icon.png
sips -z 32 32 "$OUT/icon-1024.png" --out site/favicon-32.png >/dev/null
cp "$B/icon.svg" assets/logo.svg
echo "Brand icons regenerated from $B"
