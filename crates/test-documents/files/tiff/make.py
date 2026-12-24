"""Makes small TIFF files of rare kinds, all with one of three pictures.

The argument is the folder for the files. It needs `tiffcp` of libtiff.
"""

import subprocess
import sys
from pathlib import Path

from PIL import Image, ImageDraw

folder = Path(sys.argv[1])


def copy(source, name, *options):
    files = (str(folder / f"{part}.tif") for part in (source, name))
    subprocess.run(["tiffcp", *options, *files], check=True)


# Short and long pieces of black and white, a line that is black from side to
# side, and lines that begin with black.
lines = Image.new("1", (1003, 48), 1)
draw = ImageDraw.Draw(lines)
draw.rectangle((0, 4, 1003, 4), fill=0)
draw.rectangle((0, 8, 90, 14), fill=0)
draw.ellipse((120, 6, 420, 42), fill=0)
draw.ellipse((200, 14, 340, 34), fill=1)
for step in range(12):
    draw.line((440 + 30 * step, 44, 470 + 30 * step, 4 + step), fill=0, width=step + 1)
for step in range(40):
    draw.point((900 + 2 * step, 20 + step % 3), fill=0)
draw.rectangle((960, 30, 1003, 40), fill=0)
lines.save(folder / "lines.tif", compression="raw", dpi=(204, 196))

colors = Image.new("RGB", (70, 40))
colors.putdata([(3 * x, 6 * y, (x * y) % 251) for y in range(40) for x in range(70)])
colors.save(folder / "colors.tif", compression="raw", dpi=(150, 150))
colors.convert("L").save(folder / "gray.tif", compression="raw", dpi=(150, 150))

reversed_bits = ("-f", "lsb2msb")
tiles = ("-t", "-w", "32", "-l", "16")
planes = ("-p", "separate")
copy("lines", "lines-fax-1d", "-c", "g3:1d")
copy("lines", "lines-fax-1d-fill", "-c", "g3:1d:fill")
copy("lines", "lines-fax-2d", "-c", "g3:2d")
copy("lines", "lines-fax-2d-reversed", *reversed_bits, "-r", "10", "-c", "g3:2d:fill")
copy("lines", "lines-fax-g4-reversed", *reversed_bits, "-c", "g4")
copy("lines", "lines-zstd-reversed", *reversed_bits, "-c", "zstd")
copy("gray", "gray-lzw-reversed", *reversed_bits, "-c", "lzw:2")
for kind in ("lzma", "zstd"):
    copy("colors", f"colors-{kind}", "-r", "9", "-c", f"{kind}:2")
    copy("gray", f"gray-{kind}-tiles", *tiles, "-B", "-c", kind)
copy("colors", "colors-planes", *planes, "-r", "9", "-c", "lzw:2")
copy("colors", "colors-planes-tiles", *planes, *tiles, "-c", "zstd:2")
copy("colors", "colors-big", "-8", "-c", "zip:2")
copy("colors", "colors-big-end", "-8", "-B", "-r", "9", "-c", "none")
