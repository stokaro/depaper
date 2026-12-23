"""Turns `page.png` into a CMYK picture with a red box in its lower part.

The arguments are the names of the two files.
"""

import sys

from PIL import Image, ImageChops

page = Image.open(sys.argv[1]).convert("L")
none = Image.new("L", page.size, 0)
picture = Image.merge("CMYK", (none, none, none, ImageChops.invert(page)))
picture.paste((0, 230, 200, 0), (125, 1500, 525, 1600))
picture.save(sys.argv[2], quality=40, dpi=(150, 150), optimize=True)
