"""Read the build stages of image/Dockerfile from standard input."""

import argparse
import json
import re
import subprocess
import sys


DIGEST = r"sha256:[0-9a-f]{64}"


def inputs(lines):
    """External stages in this file use a global ARG with a pinned default."""
    pins = {}
    stages = {"scratch"}
    used = set()
    started = False
    for line in lines:
        words = line.split()
        if not words:
            continue
        if words[0].upper() == "ARG" and not started:
            match = re.fullmatch(
                r"([A-Z_]+)=([a-z0-9-]+:[A-Za-z0-9_.-]+@" + DIGEST + r")",
                " ".join(words[1:]),
            )
            if not match or match[1] in pins:
                raise ValueError(f"Expected a unique, pinned base image in {line.strip()}")
            pins[match[1]] = match[2]
        if words[0].upper() != "FROM":
            continue
        started = True
        if len(words) != 2 and not (len(words) == 4 and words[2].upper() == "AS"):
            raise ValueError(f"Check the base image in {line.strip()}")
        source = words[1]
        if source not in stages:
            name = re.fullmatch(r"\$\{([A-Z_]+)\}", source)
            if not name or name[1] not in pins:
                raise ValueError(f"Use a pinned ARG for {source}")
            used.add(name[1])
        if len(words) == 4:
            stages.add(words[3])
    if not pins or used != pins.keys():
        raise ValueError("Missing or unused base images")
    return pins


def check_tags(pins, inspect):
    problems = []
    for name, image in pins.items():
        tag, pinned = image.split("@")
        index = inspect(tag)
        digest = index.get("digest", "")
        if not re.fullmatch(DIGEST, digest):
            raise ValueError(f"Could not read the index digest for {tag}")
        platforms = [item.get("platform", {}) for item in index.get("manifests", [])]
        for arch in ("amd64", "arm64"):
            if not any(p.get("os") == "linux" and p.get("architecture") == arch for p in platforms):
                problems.append(f"{tag} has no linux/{arch} image")
        if digest != pinned:
            problems.append(f"Review the new index for {name}={tag}@{digest}")
    return problems


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check-tags", metavar="CONTEXT", help="compare with Docker Hub")
    args = parser.parse_args()
    if args.check_tags is not None and not args.check_tags.strip():
        parser.error("--check-tags requires a Docker context")
    pins = inputs(sys.stdin)
    for name, image in pins.items():
        print(f"{name}={image}")
    if args.check_tags:
        def inspect(tag):
            return json.loads(subprocess.check_output([
                "docker", "--context", args.check_tags, "buildx", "imagetools",
                "inspect", "--format", "{{json .Manifest}}", tag,
            ]))

        problems = check_tags(pins, inspect)
        if problems:
            sys.exit("\n".join(problems))


if __name__ == "__main__":
    try:
        main()
    except ValueError as error:
        sys.exit(str(error))
