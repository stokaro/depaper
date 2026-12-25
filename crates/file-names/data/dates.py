"""Writes dates.txt, the names and forms of dates for `localize_date`.

The values come from the Unicode CLDR, version 47, in the form that the Python
library Babel 2.18.0 gives them. Existing file names were made with the same
values, so another version would move files. README.md has the steps.

    pip install babel==2.18.0
    python3 dates.py > dates.txt

A line without a space at the start is a locale. The lines below it have the
values that differ from the locale without the last part of its name, so
`de_AT` has only what is not in `de`. The first locale is `root`.
"""

from multiprocessing import get_context

from babel import __version__, localedata
from babel.core import Locale, UnknownLocaleError, get_global

assert __version__ == "2.18.0"

WIDTHS = {"wide": "4", "abbreviated": "3", "narrow": "5", "short": "6"}
LENGTHS = ["full", "long", "medium", "short"]


def listed(values):
    values = list(values)
    assert all(value and "|" not in value for value in values), values
    return "|".join(values)


def clock(seconds):
    assert seconds % 60 == 0
    return str(seconds // 60)


def periods(rules):
    """`noon 720|morning1 360-720`: the minutes of a day."""
    parts = []
    for name, times in rules.items():
        for time in times:
            if "at" in time:
                assert set(time) == {"at"}
                parts.append(f"{name} {clock(time['at'])}")
            else:
                assert set(time) == {"from", "before"}
                parts.append(f"{name} {clock(time['from'])}-{clock(time['before'])}")
    # A single moment goes before the times around it.
    return "|".join(sorted(parts, key=lambda part: "-" in part))


def values(name):
    locale = Locale.parse(name)
    assert str(locale) == name, name
    result = {}
    kinds = [
        ("M", "L", locale.months, range(1, 13)),
        ("E", "c", locale.days, range(7)),
        ("Q", "q", locale.quarters, range(1, 5)),
    ]
    for inside, alone, names, keys in kinds:
        for key, context in [(inside, "format"), (alone, "stand-alone")]:
            for width, names_of_width in names[context].items():
                found = [names_of_width.get(number) for number in keys]
                if any(found):
                    result[key + WIDTHS[width]] = listed(found)
    for width in ["wide", "abbreviated", "narrow"]:
        result["G" + WIDTHS[width]] = listed(locale.eras[width][era] for era in [0, 1])
        for key, context in [("B", "format"), ("b", "stand-alone")]:
            names = sorted(locale.day_periods[context].get(width, {}).items())
            result[key + WIDTHS[width]] = listed(f"{key} {name}" for key, name in names) or "-"
    # The forms outside a date are the same as the others in most languages.
    for key in [key for key in result if key[0] in "Lcqb"]:
        inside = {"L": "M", "c": "E", "q": "Q", "b": "B"}[key[0]] + key[1]
        if result[key] == result.get(inside):
            result[key] = "="
    for length in LENGTHS:
        result["d" + length[0]] = locale.date_formats[length].pattern
        result["t" + length[0]] = locale.time_formats[length].pattern
        result["j" + length[0]] = str(locale.datetime_formats[length])
    result["Z"] = locale.zone_formats["gmt"].replace("%s", "{0}")
    utc = locale.time_zones.get("Etc/UTC", {})
    for key, length in [("z4", "long"), ("z3", "short")]:
        result[key] = utc.get(length, {}).get("standard") or "-"
    result["w"] = f"{locale.first_week_day} {locale.min_week_days}"
    result["r"] = periods(locale.day_period_rules.get(None, {})) or "-"
    return result


def aliases(names):
    """Other names of the locales, such as `zh_TW` for `zh_Hant_TW`."""
    found = {}
    languages = {name.split("_")[0] for name in names}
    territories = {name.split("_")[-1] for name in names if "_" in name}
    territories = {part for part in territories if part.isupper() and len(part) < 4}
    territories |= {part for part in territories if part.isdigit()}
    old = get_global("language_aliases")
    for name in sorted(languages | set(old)):
        for territory in ["", *sorted(territories)]:
            full = f"{name}_{territory}".rstrip("_")
            if full in names:
                continue
            try:
                locale = str(Locale.parse(full))
            except (ValueError, UnknownLocaleError):
                continue
            new = full.replace(name, old.get(name, name), 1)
            if new not in names and (new == full or found.get(new) != locale):
                found[full] = locale
            elif territory == "":
                found[full] = locale
    return found


def main():
    names = ["root", *sorted(localedata.locale_identifiers())]
    # A language without its own names of months, such as Hebrew, changes those
    # of all languages that Babel loads after it. So each one has a process.
    with get_context("fork").Pool(maxtasksperchild=1) as pool:
        every = dict(zip(names, pool.map(values, names, chunksize=1)))
    print("# Written by dates.py from the Unicode CLDR 47, see LICENSE-UNICODE.")
    for name, own in every.items():
        base = name.rpartition("_")[0]
        while base and base not in every:
            base = base.rpartition("_")[0]
        base = {} if name == "root" else every[base or "root"]
        assert set(base) <= set(own), name
        own = {key: value for key, value in own.items() if base.get(key) != value}
        print(name)
        for key, value in own.items():
            assert "\n" not in value
            print("", key, value)
    print("=")
    for other, name in aliases(set(names) - {"root"}).items():
        print(other, name)


main()
