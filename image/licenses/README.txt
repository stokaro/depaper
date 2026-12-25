The licenses of everything in this image

files.txt          each file, the part that it belongs to, and the license of the part
depaper.txt        Depaper itself, under the MIT License
rust.txt           the Rust packages in the program depaper, and the fonts in them
rust-tools.txt     the Rust packages in coreutils, diffutils, find, grep and xargs
rust-library.html  the standard library of Rust in these programs
font.txt           the font Liberation Serif in the program depaper
date-names.txt     the Unicode CLDR, for the names of months and days in the program depaper
babel.txt          the library Babel, for the parts of depaper that write dates like Babel
web/               the packages, the font and other parts of the web interface
pdfium/            the library PDFium and the parts in it
ptah/              the program ptah, and the Go modules in it. Four of them are under the
                   MPL-2.0: go-sql-driver/mysql, hashicorp/hcl/v2, hashicorp/go-plugin
                   and hashicorp/yamux. cyphar/filepath-securejoin is so in part.
                   modules.txt says how to get their source
gosu/              the program gosu, and the Go modules in it
system/            the C library musl, the time zones, the certificates and the languages
fonts/             the fonts for PDFs without their own
libraries/         the libraries in C inside of bash, curl, gzip and qpdf
oils/              the program bash. changes.txt says what Depaper changed in it
<name>/            the program with this name

No file is under the GPL, the LGPL or the AGPL. The compiler GCC puts parts of its own
library into each program in C or C++. These parts are under the GPL with the GCC
Runtime Library Exception, which allows them in a program under any license:
https://www.gnu.org/licenses/gcc-exception-3.1.html

versions.txt has the version of each part and the place of its source.
