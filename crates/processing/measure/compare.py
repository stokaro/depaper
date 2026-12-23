"""Compares results with the expected facts and prints a table.

Usage: compare.py <documents> <results> [<other results>]

The results come from the program `depaper-processing` or from `reference.py`.
Poppler reads the archive files, because Depaper does not use it, and veraPDF
checks them. DEPAPER_VERAPDF is the path of its JAR file. With two folders of
results, each cell has the value of the first one and then the other one.
"""

import collections
import json
import os
import pathlib
import re
import subprocess
import sys
from xml.etree import ElementTree

WITHOUT_SPACES = ("chi_sim", "jpn")


def output(*command):
    return subprocess.run(command, capture_output=True, check=False).stdout.decode("utf-8", "replace")


def plain(word):
    """Some fonts have one letter for two, and the facts have two."""
    for sign, letters in (("\ufb03", "ffi"), ("\ufb00", "ff"), ("\ufb01", "fi"), ("\ufb02", "fl")):
        word = word.replace(sign, letters)
    return word


def count(document, text):
    """How many words are found, and how many are there that nobody wants."""
    wanted = [plain(word["text"]) for page in document["pages"] for word in page["words"]]
    if any(page["language"] in WITHOUT_SPACES for page in document["pages"]):
        text = "".join(text.split())
        return sum(word in text for word in wanted), 0
    there = collections.Counter(plain(word) for word in text.split())
    found = (collections.Counter(wanted) & there).total()
    return found, there.total() - found


def pages_of(archive):
    """The size of each page as a reader sees it."""
    lines = output("pdfinfo", "-l", "100000", str(archive))
    sizes = re.findall(r"^Page +\d+ size: +([\d.]+) x ([\d.]+)", lines, re.MULTILINE)
    turns = re.findall(r"^Page +\d+ rot: +(\d+)", lines, re.MULTILINE)
    for (width, height), turn in zip(sizes, turns):
        size = (float(width), float(height))
        yield size if int(turn) % 180 == 0 else size[::-1]


def in_place(document, archive):
    """How many words have their middle inside the box where they belong."""
    # The program can write signs that XML does not allow.
    text = re.sub(r"[\x00-\x08\x0b\x0c\x0e-\x1f]", "", output("pdftotext", "-bbox", str(archive), "-"))
    if not text:
        return 0
    name = "{http://www.w3.org/1999/xhtml}"
    result = 0
    for page, seen in zip(document["pages"], ElementTree.fromstring(text).iter(name + "page")):
        places = collections.defaultdict(list)
        for word in seen.iter(name + "word"):
            x1, y1, x2, y2 = (float(word.get(key)) for key in ("xMin", "yMin", "xMax", "yMax"))
            letters = plain(word.text or "")
            # Words from right to left are listed as they are drawn.
            for order in {letters, letters[::-1]}:
                places[order].append(((x1 + x2) / 2, (y1 + y2) / 2))
        for word in page["words"]:
            inside = [
                place
                for place in places[plain(word["text"])]
                if word["left"] <= place[0] <= word["right"] and word["top"] <= place[1] <= word["bottom"]
            ]
            result += bool(inside)
    return result


def valid(files):
    """The files that veraPDF accepts at the level that they claim."""
    if not files:
        return set()
    java = ["java", "-cp", os.environ["DEPAPER_VERAPDF"], "org.verapdf.apps.GreenfieldCliWrapper"]
    lines = output(*java, "--flavour", "0", "--format", "text", *map(str, files)).splitlines()
    return {line.split(" ", 1)[1].rsplit(" ", 1)[0] for line in lines if line.startswith("PASS ")}


def measure(document, folder, accepted):
    result = json.loads((folder / "result.json").read_text())
    if "error" in result:
        return None
    found, wrong = count(document, (folder / "text.txt").read_text())
    values = {"found": found, "wrong": wrong, "seconds": round(result["seconds"], 1)}
    values["pages"] = result["page_count"] or "–"
    archive = folder / "archive.pdf"
    if document["media_type"] == "application/pdf" and "report" in result and archive.exists():
        pages = result["report"]["pages"]
        values["kept"] = f"{sum(not page['picture'] for page in pages)} of {len(pages)}" if pages else "–"
    if not archive.exists():
        return values
    sizes = list(pages_of(archive))
    pairs = list(zip(document["pages"], sizes))
    off = [abs(page[side] - size[i]) for page, size in pairs for i, side in enumerate(("width", "height"))]
    values |= {
        "archive": f"{len(sizes)} pages" if len(sizes) != 1 else "1 page",
        "archive found": count(document, output("pdftotext", str(archive), "-"))[0],
        "in place": in_place(document, archive),
        "off": f"{max(off, default=0):.1f}",
        "valid": "yes" if str(archive) in accepted else "**no**",
        "kB": round(archive.stat().st_size / 1000),
    }
    return values


COLUMNS = {
    "found": "Found in the text",
    "wrong": "Wrong words",
    "pages": "Pages",
    "archive": "Archive file",
    "kept": "Pages kept",
    "archive found": "Found in it",
    "in place": "In place",
    "off": "Page off by, points",
    "valid": "Valid",
    "kB": "Size, kB",
    "seconds": "Seconds",
}


def main():
    documents, *results = map(pathlib.Path, sys.argv[1:])
    facts = json.loads((documents / "facts.json").read_text())
    names = [document for document in facts if all((folder / document["name"] / "result.json").exists() for folder in results)]
    archives = [folder / document["name"] / "archive.pdf" for folder in results for document in names]
    accepted = valid([archive for archive in archives if archive.exists()])
    print("| Document | Words |", " | ".join(COLUMNS.values()), "|")
    print("| --- | ---: |", " | ".join(["---:"] * len(COLUMNS)), "|")
    sums = [collections.Counter() for _ in results]
    all_words = 0
    for document in names:
        measured = [measure(document, folder / document["name"], accepted) for folder in results]
        words = sum(len(page["words"]) for page in document["pages"])
        cells = []
        for key in COLUMNS:
            values = ["failed" if values is None and key == "found" else (values or {}).get(key, "–") for values in measured]
            cells.append(" / ".join(map(str, values)))
        print(f"| `{document['name']}` | {words} |", " | ".join(cells), "|")
        if None not in measured:
            all_words += words
            for total, values in zip(sums, measured):
                total.update({key: value for key, value in values.items() if isinstance(value, (int, float)) and key != "pages"})
                total["archive files"] += "archive" in values
                total["valid files"] += values.get("valid") == "yes"
    print(f"\nDocuments that all processed: {all_words} words")
    for folder, total in zip(results, sums):
        print(folder, {key: round(value, 1) for key, value in total.items()})


main()
