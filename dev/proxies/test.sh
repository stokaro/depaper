#!/bin/sh
# Signs in and out with a real browser, behind nginx, Traefik and Caddy.
#
#   cargo build -p depaper
#   tools/install-ptah.sh target/ptah
#   (cd web && pnpm install && pnpm build && pnpm exec playwright install)
#   dev/proxies/test.sh
#
# The program must be one for Linux. DEPAPER_PROGRAM and DEPAPER_PTAH can name
# other files. Arguments go to Playwright.
set -eu
cd "$(dirname "$0")/../.."

folder=target/proxies
rm -rf "$folder"
mkdir -p "$folder"
cp "${DEPAPER_PROGRAM:-target/debug/depaper}" "$folder/depaper"
cp "${DEPAPER_PTAH:-target/ptah/ptah}" "$folder/ptah"
cp -R web/dist "$folder/web"

DEPAPER_TEST_PASSWORD=$(openssl rand -hex 20)
export DEPAPER_TEST_PASSWORD

compose() {
    docker compose -f dev/proxies/compose.yaml "$@"
}
trap 'compose down --volumes --rmi local' EXIT
compose up --build --wait --quiet-pull
(cd web && pnpm exec playwright test --config proxies/playwright.config.ts "$@") || {
    compose logs --no-color > "$folder/log.txt"
    exit 1
}
