"""Draws a page in each of four scripts, 200 dpi, and lists its words.

The argument is the folder for the pictures. Chinese and Japanese have no
spaces, so there each line is one word.
"""

import sys

import cairo
import gi
from PIL import Image

gi.require_version("Pango", "1.0")
gi.require_version("PangoCairo", "1.0")
from gi.repository import Pango, PangoCairo  # noqa: E402

DPI = 200
SCALE = DPI / 72
WIDTH, HEIGHT = 595.28, 841.89
MARGIN = 60

PAGES = {
    "arabic": ("Noto Naskh Arabic 16", "ar", [
        "إشعار من جمعية البستان",
        "سيعقد الاجتماع القادم يوم الخميس في قاعة المكتبة.",
        "يبدأ اللقاء في الساعة السادسة مساء، ويستمر نحو ساعتين.",
        "رقم العضوية هو 40713، ورسوم السنة هي 85 يورو.",
        "يرجى إحضار هذه الرسالة معكم.",
    ]),
    "hebrew": ("Noto Serif Hebrew 16", "he", [
        "הודעה מאת אגודת הבוסתן",
        "הפגישה הבאה תתקיים ביום חמישי באולם הספרייה.",
        "נתחיל בשעה שש בערב, והדיון יימשך כשעתיים.",
        "מספר החבר שלכם הוא 40713 ודמי השנה הם 85 שקלים.",
        "אנא הביאו איתכם את המכתב הזה.",
    ]),
    "chinese": ("Noto Serif CJK SC 16", "zh-cn", [
        "果园协会通知",
        "下一次会议将于星期四在图书馆大厅举行。",
        "会议晚上六点开始，大约持续两个小时。",
        "您的会员号码是40713，今年的会费是85元。",
        "请您到场时带上这封信。",
    ]),
    "japanese": ("Noto Serif CJK JP 16", "ja", [
        "果樹園協会からのお知らせ",
        "次の会議は木曜日に図書館のホールで開かれます。",
        "会議は午後六時に始まり、約二時間続きます。",
        "あなたの会員番号は40713で、今年の会費は8500円です。",
        "当日はこの手紙をお持ちください。",
    ]),
}


def boxes(layout, line, left, top):
    """Each word of the line with the box around its ink, in points."""
    ends, end = [], 0
    for word in line.split(" "):
        start = end
        end = start + len(word.encode())
        ends.append((word, start, end))
        end += 1
    found = [[] for _ in ends]
    clusters = layout.get_iter()
    while True:
        ink, _ = clusters.get_cluster_extents()
        for index, (_, start, end) in enumerate(ends):
            if start <= clusters.get_index() < end and ink.width:
                found[index].append(ink)
        if not clusters.next_cluster():
            break
    for (word, _, _), inks in zip(ends, found):
        x = min(ink.x for ink in inks) / Pango.SCALE
        y = min(ink.y for ink in inks) / Pango.SCALE
        right = max(ink.x + ink.width for ink in inks) / Pango.SCALE
        bottom = max(ink.y + ink.height for ink in inks) / Pango.SCALE
        yield word, (left + x, top + y, left + right, top + bottom)


def draw(folder, name, font, language, lines):
    size = (round(WIDTH * SCALE), round(HEIGHT * SCALE))
    surface = cairo.ImageSurface(cairo.FORMAT_RGB24, *size)
    context = cairo.Context(surface)
    context.set_source_rgb(1, 1, 1)
    context.paint()
    context.set_source_rgb(0, 0, 0)
    context.scale(SCALE, SCALE)
    facts = [f"page {WIDTH} {HEIGHT}"]
    for number, line in enumerate(lines):
        layout = PangoCairo.create_layout(context)
        PangoCairo.context_set_resolution(layout.get_context(), 72)
        layout.get_context().set_language(Pango.Language.from_string(language))
        layout.set_font_description(Pango.FontDescription(font))
        layout.set_text(line, -1)
        assert layout.get_unknown_glyphs_count() == 0
        width = layout.get_pixel_extents()[1].width
        assert width < WIDTH - 2 * MARGIN
        is_from_right = Pango.find_base_dir(line, -1) == Pango.Direction.RTL
        left = WIDTH - MARGIN - width if is_from_right else MARGIN
        top = MARGIN + 45 * number
        context.move_to(left, top)
        PangoCairo.show_layout(context, layout)
        for word, place in boxes(layout, line, left, top):
            facts.append(" ".join(f"{value:.2f}" for value in place) + " " + word)
    surface.flush()
    picture = Image.frombuffer("RGB", size, surface.get_data(), "raw", "BGRX", surface.get_stride())
    picture.convert("L").save(f"{folder}/{name}.png", dpi=(DPI, DPI), optimize=True)
    with open(f"{folder}/{name}.words", "w", encoding="utf-8") as file:
        file.write("\n".join(facts) + "\n")


for name, (font, language, lines) in PAGES.items():
    draw(sys.argv[1], name, font, language, lines)
