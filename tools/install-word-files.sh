#!/bin/sh
# Downloads real files of Microsoft Word, about 700 kB, from the tests of other
# projects. The files are under Apache-2.0 or MIT. They are only for tests and
# not a part of Depaper. Some name their author, and Word embeds parts of fonts
# that are not free, so they do not belong into this repository.
#
#   tools/install-word-files.sh <directory>
set -eu

directory=$1
if command -v sha256sum >/dev/null; then check=sha256sum; else check="shasum -a 256"; fi

pdf_js=mozilla/pdf.js/7204814331937410c6ba1b45f4fdc4c9aace24f9/test/pdfs
tika=apache/tika/67c71c1e8724d951ff2190a8f5e9940fcb825a0b
tika_pdf=$tika/tika-parsers/tika-parsers-standard/tika-parsers-standard-modules
tika_pdf=$tika_pdf/tika-parser-pdf-module/src/test/resources/test-documents
pdfbox=apache/pdfbox/1a25632d28d3209f46660fc202f41938d359ab58
pdfpig=UglyToad/PdfPig/292ccd9c9897ea8fc98c06e2d068505ed7a4b35a
pdfplumber=jsvine/pdfplumber/af4c1b149d736e876197c345a6b0378d17b3d189
pdfminer=pdfminer/pdfminer.six/0bd92531dde2a51931503ddfacf26d8c529c0b63
camelot=camelot-dev/camelot/a9a77a11dcc308cac3a3a08d8625f852e6fe2e05

mkdir -p "$directory"
work=$(mktemp -d "$directory/download.XXXXXX")
trap 'rm -rf "$work"' EXIT

# <name here> <checksum> <path>
while read -r name sum path; do
    file=$directory/$name
    if [ -f "$file" ] && echo "$sum  $file" | $check -c - >/dev/null 2>&1; then
        continue
    fi
    curl --fail --silent --show-error --location --retry 5 --retry-all-errors --output "$work/$name" \
        "https://raw.githubusercontent.com/$path"
    if ! echo "$sum  $work/$name" | $check -c - >/dev/null 2>&1; then
        echo "$name does not have the checksum in this script. It comes from $path." >&2
        exit 1
    fi
    mv "$work/$name" "$file"
done <<FILES
2007-footer.pdf f7a769a35ba90077d9e96c5bc3847b55235e70fe3e943a4d5aa84f26958598aa $tika_pdf/testPageNumber.pdf
2007-text-boxes.pdf b61a9f3ebbd959518c1b07e27ff89f8530f4671824ac2b6071d051d0d2a300d5 $tika_pdf/testPDFTwoTextBoxes.pdf
2013-link.pdf d2ff3a8cc84e0387792b86e490823851115387ffab340f599cc5ced338228fdc $tika_pdf/testMicrosoftIRMServices.pdf
2016-pdf-a.pdf f0d3b0e32007d4b385b8d31bd759ce0b3ec8a465d48dc7471b99faf5d8bd3b57 $pdfbox/pdfbox/src/test/resources/input/merge/PDFA3A.pdf
2019-japanese-picture.pdf 03dc20f6e920cb6c192175b52bf3ad1577838cbbc30dfd01e9edbfd43abe36b3 $pdf_js/issue17147.pdf
365-headings.pdf ffb3c15c52194d3921e0ebd11202f07aa30c73994f40e5d825dea09e00b94b99 $pdf_js/bug2013793.pdf
365-paragraphs.pdf 760e55b16d2005afe0c02cfc0f83bf52f7a08ca48191b3e3defde898ecf10142 $pdf_js/bug2014080.pdf
365-picture.pdf b43c7ba6ff2de3d8f9a22614430242e68c68169e81af478b9226a7e19ab17cc6 $pdf_js/issue14627.pdf
365-styles.pdf 2c64f131c34d3ea2188335ab1fe2e22ad5337529b0ec502e6a465bc32265b654 $pdfpig/src/UglyToad.PdfPig.Tests/Integration/Documents/bold-italic.pdf
365-print-ticket.pdf d53035f5ea1aae5580250101a3c08db1fe8b7f258b9bce9bc9ae2b404ab87627 $tika/tika-core/src/test/resources/org/apache/tika/mime/test-pdf-with-print-ticket-header.pdf
365-tables.pdf 9ac99cf86d3dd9b8e3773b773b942ec784c9e4b6e36febe1637767468e96526a $camelot/tests/files/multiple_tables.pdf
online-picture.pdf ce664b97ca3f765ad6a82352c2555cbfcd687d554722341413d633178164fad4 $pdfplumber/tests/pdfs/image_structure.pdf
macos-chinese.pdf ff7440dd49b03b58af05c7a4ff9a8156174bbee93991eeeb928656e5a01cf1fa $pdf_js/issue15690.pdf
macos-sizes.pdf 71263e0dc1652e4949c5629c23320a4054b2be53bed10289e6f1f16e4ee22e68 $pdfminer/samples/font-size-test.pdf
FILES
