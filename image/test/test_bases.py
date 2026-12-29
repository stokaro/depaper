"""Run with python3 -B image/test/test_bases.py."""

import subprocess
import sys
import unittest
from pathlib import Path

from bases import check_tags, inputs


SHA = "sha256:" + "a" * 64
BASE = f"alpine:3.25@{SHA}"
FIRST = f"ARG ALPINE={BASE}"
FILE = [FIRST, "FROM ${ALPINE} AS tools", "FROM tools AS program", "FROM scratch"]


def index(digest=SHA, second="linux"):
    return {
        "digest": digest,
        "manifests": [
            {"platform": {"os": "linux", "architecture": "amd64"}},
            {"platform": {"os": second, "architecture": "arm64", "variant": "v8"}},
            {"platform": {"os": "unknown", "architecture": "unknown"}},
        ],
    }


class BaseImages(unittest.TestCase):
    def test_only_external_inputs(self):
        self.assertEqual(inputs(FILE), {"ALPINE": BASE})
        self.assertEqual(inputs(FILE + ["FROM ${ALPINE}"]), {"ALPINE": BASE})

    def test_each_from_must_resolve(self):
        for lines in (
            ["FROM alpine:3.25"],
            FILE[1:],
            ["ARG ALPINE=alpine:3.25", *FILE[1:]],
            [FIRST[:-1], *FILE[1:]],
            [FIRST, *FILE],
            [*FILE, "   from node:24 AS web"],
            [*FILE, "FROM ${MISSING}"],
            [*FILE, "FROM --platform=linux/amd64 node:24"],
            [FIRST, "FROM scratch"],
            [],
        ):
            with self.subTest(lines=lines), self.assertRaises(ValueError):
                inputs(lines)

    def test_an_empty_context_cannot_skip_the_online_check(self):
        run = subprocess.run(
            [sys.executable, "-B", Path(__file__).with_name("bases.py"), "--check-tags", ""],
            input="\n".join(FILE), text=True, capture_output=True,
        )
        self.assertEqual(run.returncode, 2)
        self.assertIn("Docker context", run.stderr)

    def test_a_tag_can_move_and_an_architecture_can_disappear(self):
        tags = inputs(FILE)
        self.assertEqual(check_tags(tags, {"alpine:3.25": index()}.__getitem__), [])
        newer = "sha256:" + "b" * 64
        errors = check_tags(tags, lambda _: index(newer))
        self.assertIn(f"ALPINE=alpine:3.25@{newer}", errors[0])
        errors = check_tags(tags, lambda _: index(second="windows"))
        self.assertIn("linux/arm64", errors[0])
        with self.assertRaises(ValueError):
            check_tags(tags, lambda _: index("invalid"))


if __name__ == "__main__":
    unittest.main()
