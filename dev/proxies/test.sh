#!/bin/sh
# Signs in and out with a real browser, behind nginx, Traefik and Caddy. Signs up
# and gets a new password with a server that catches the mail.
#
#   cargo build -p depaper
#   tools/install-ptah.sh target/ptah
#   (cd web && pnpm install && pnpm build && pnpm exec playwright install)
#   dev/proxies/test.sh
#
# The program must be one for Linux. DEPAPER_PROGRAM, DEPAPER_PTAH and
# DEPAPER_PDFIUM can name other files. Arguments go to Playwright.
set -eu
cd "$(dirname "$0")/../.."

folder=target/proxies
rm -rf "$folder"
mkdir -p "$folder"
cp "${DEPAPER_PROGRAM:-target/debug/depaper}" "$folder/depaper"
cp "${DEPAPER_PTAH:-target/ptah/ptah}" "$folder/ptah"
[ -n "${DEPAPER_PDFIUM:-}" ] || tools/install-pdfium.sh target/pdfium
cp "${DEPAPER_PDFIUM:-target/pdfium/libpdfium.so}" "$folder/libpdfium.so"
cp -R web/dist "$folder/web"

DEPAPER_TEST_PASSWORD=$(openssl rand -hex 20)
export DEPAPER_TEST_PASSWORD

compose() {
    docker compose -f dev/proxies/compose.yaml "$@"
}
trap 'compose down --volumes --rmi local' EXIT
compose up --build --wait --quiet-pull || { compose logs --no-color; exit 1; }
(cd web && pnpm exec playwright test --config proxies/playwright.config.ts "$@") || {
    compose logs --no-color > "$folder/log.txt"
    exit 1
}
