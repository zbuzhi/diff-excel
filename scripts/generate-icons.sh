#!/bin/sh
# Rebuild native icon sizes from the vector artwork on macOS.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT HUP INT TERM
iconset="$work/DiffExcel.iconset"
mkdir -p "$iconset"
# AppKit renders the SVG without requiring an extra graphics package.
swift - <<'SWIFT'
import AppKit
let source = URL(fileURLWithPath: "assets/diff-excel.svg")
let destination = URL(fileURLWithPath: "assets/diff-excel.png")
guard let image = NSImage(contentsOf: source),
      let bitmap = NSBitmapImageRep(bitmapDataPlanes: nil, pixelsWide: 1024, pixelsHigh: 1024,
          bitsPerSample: 8, samplesPerPixel: 4, hasAlpha: true, isPlanar: false,
          colorSpaceName: .deviceRGB, bytesPerRow: 0, bitsPerPixel: 0),
      let context = NSGraphicsContext(bitmapImageRep: bitmap) else { fatalError("Cannot render icon") }
NSGraphicsContext.current = context
image.draw(in: NSRect(x: 0, y: 0, width: 1024, height: 1024))
try bitmap.representation(using: .png, properties: [:])!.write(to: destination, options: .atomic)
SWIFT
for size in 16 32 128 256 512; do
  double=$((size * 2))
  sips -z "$size" "$size" assets/diff-excel.png --out "$iconset/icon_${size}x${size}.png" >/dev/null
  sips -z "$double" "$double" assets/diff-excel.png --out "$iconset/icon_${size}x${size}@2x.png" >/dev/null
done
cp "$iconset/icon_256x256.png" assets/icon-256.png
iconutil -c icns "$iconset" -o assets/DiffExcel.icns
