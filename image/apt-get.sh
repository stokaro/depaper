#!/bin/sh
echo "error: this image has no packages of Debian, so ${0##*/} did nothing. Build your own image with" \
    "Depaper on Debian, and your script works there:" \
    "https://github.com/stokaro/depaper/blob/main/docs/image.md#the-image-on-debian" >&2
exit 1
