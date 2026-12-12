#!/usr/bin/env python3
"""Trace Wine's bitmap fonts into outline TTFs that egui can rasterise.

Every set pixel becomes part of a square outline, so text drawn at the strike's
native pixel size (or an integer multiple) reproduces the bitmap exactly.

Usage: trace_fonts.py <wine-font-dir> <output-dir>    (requires fontTools)
"""
import sys
from pathlib import Path

from fontTools.fontBuilder import FontBuilder
from fontTools.pens.ttGlyphPen import TTGlyphPen
from fontTools.ttLib import TTFont

UNITS = 64  # Font units per bitmap pixel.
FONTS = [("system.ttf", 16, "RetroSystem"), ("ms_sans_serif.ttf", 13, "RetroSans")]


def trace(rows, left, top):
    """Return one rectangle per horizontal pixel run, merged downwards."""
    pen = TTGlyphPen(None)
    pending = {}
    for y, row in enumerate([*rows, []]):
        runs, start = [], None
        for x, bit in enumerate([*row, 0]):
            if bit and start is None:
                start = x
            elif not bit and start is not None:
                runs.append((start, x))
                start = None
        for run in [r for r in pending if r not in runs]:
            y0 = pending.pop(run)
            x0, x1 = ((left + x) * UNITS for x in run)
            hi, lo = (top - y0) * UNITS, (top - y) * UNITS
            pen.moveTo((x0, lo))
            for point in ((x0, hi), (x1, hi), (x1, lo)):
                pen.lineTo(point)
            pen.closePath()
        for run in runs:
            pending.setdefault(run, y)
    return pen.glyph()


def pixel_rows(bitmap, width, height):
    """Unpack a glyph bitmap into rows of 0/1 values."""
    # EBDT formats 1 and 6 pad every row to a full byte, the others do not.
    aligned = type(bitmap).__name__.endswith(("_1", "_6"))
    stride = (width + 7) // 8 * 8 if aligned else width
    data = bitmap.imageData
    return [
        [data[bit // 8] >> (7 - bit % 8) & 1 for bit in range(y * stride, y * stride + width)]
        for y in range(height)
    ]


def convert(source, ppem, family, target):
    """Trace the `ppem` strike of `source` and write it to `target`."""
    font = TTFont(source)
    index = next(i for i, s in enumerate(font["EBLC"].strikes) if s.bitmapSizeTable.ppemY == ppem)
    bitmaps = font["EBDT"].strikeData[index]
    line = font["EBLC"].strikes[index].bitmapSizeTable.hori
    cmap = font.getBestCmap()

    def load(name):
        """Return rows, left, top and advance of a glyph."""
        bitmap = bitmaps[name]
        if "data" in vars(bitmap):  # fontTools decompiles lazily.
            bitmap.decompile()
        m = vars(bitmap).get("metrics") or next(
            table.metrics for table in font["EBLC"].strikes[index].indexSubTables if name in table.names
        )
        left = getattr(m, "BearingX", getattr(m, "horiBearingX", 0))
        top = getattr(m, "BearingY", getattr(m, "horiBearingY", 0))
        advance = getattr(m, "Advance", getattr(m, "horiAdvance", 0))
        return pixel_rows(bitmap, m.width, m.height), left, top, advance

    # The system font has the same bar for a few characters that were never drawn.
    oe, florin = load(cmap[0x152])[0], load(cmap[0x192])[0]
    placeholder = oe if oe == florin else None

    glyphs, metrics, mapping = {".notdef": TTGlyphPen(None).glyph()}, {".notdef": (8 * UNITS, 0)}, {}
    for code, name in sorted(cmap.items()):
        if code < 0x20 or name not in bitmaps:
            continue
        rows, left, top, advance = load(name)
        if rows == placeholder:
            continue
        glyphs[name], metrics[name], mapping[code] = trace(rows, left, top), (advance * UNITS, left * UNITS), name

    builder = FontBuilder(ppem * UNITS, isTTF=True)
    builder.setupGlyphOrder(list(glyphs))
    builder.setupCharacterMap(mapping)
    builder.setupGlyf(glyphs)
    builder.setupHorizontalMetrics(metrics)
    ascent, descent = line.ascender * UNITS, line.descender * UNITS
    builder.setupHorizontalHeader(ascent=ascent, descent=descent)
    notice = {n.nameID: str(n) for n in font["name"].names if n.nameID in (0, 13)}
    builder.setupNameTable({"familyName": family, "styleName": "Regular",
                            "copyright": notice[0] + "; outlines traced from the Wine bitmaps",
                            "licenseDescription": notice[13]})
    builder.setupOS2(sTypoAscender=ascent, sTypoDescender=descent, usWinAscent=ascent, usWinDescent=-descent)
    builder.setupPost()
    builder.save(target)
    print(target, len(mapping), "glyphs, ascent", line.ascender, "descent", line.descender)


if __name__ == "__main__":
    for file, size, name in FONTS:
        convert(Path(sys.argv[1]) / file, size, name, Path(sys.argv[2]) / f"{name}.ttf")
