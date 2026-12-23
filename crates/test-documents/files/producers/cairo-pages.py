"""Draws two pages with cairo. The argument is the name of the file."""

import sys

import cairo
import gi


gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Pango, PangoCairo  # noqa: E402

surface = cairo.PDFSurface(sys.argv[1], 595.276, 841.89)
context = cairo.Context(surface)


def text(font, top, content):
    layout = PangoCairo.create_layout(context)
    layout.set_font_description(Pango.FontDescription(font))
    layout.set_width(470 * Pango.SCALE)
    layout.set_text(content, -1)
    context.move_to(60, top)
    PangoCairo.show_layout(context, layout)


text("Liberation Sans 12", 60, "Marlowe Street Boiler Service")
text("Liberation Serif 9", 100, "Your customer number is 40713 and the number of this report is 2025-0318. Nothing is due now, because the amount is part of your service contract.")
surface.show_page()
text("LM Roman 10, 9", 60, "The next inspection is planned for March 2026. We will send you a postcard with three possible dates in January.")
surface.finish()
