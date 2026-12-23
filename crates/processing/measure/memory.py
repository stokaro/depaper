"""Runs a command and prints the most memory that it and its children had.

Usage: memory.py <command> [arguments]

It looks at the resident memory of all processes 50 times a second (Linux).
"""

import collections
import os
import pathlib
import subprocess
import sys
import time

PAGE = os.sysconf("SC_PAGESIZE")


def processes():
    for folder in pathlib.Path("/proc").glob("[0-9]*"):
        try:
            state = (folder / "stat").read_text().rpartition(")")[2].split()
            size = int((folder / "statm").read_text().split()[1]) * PAGE
        except (OSError, IndexError):
            continue
        yield int(folder.name), int(state[1]), size


def tree(root):
    children, sizes = collections.defaultdict(list), {}
    for number, parent, size in processes():
        children[parent].append(number)
        sizes[number] = size
    waiting, found = [root], []
    while waiting:
        number = waiting.pop()
        found.append(sizes.get(number, 0))
        waiting += children[number]
    return found


command = subprocess.Popen(sys.argv[1:], stdout=subprocess.DEVNULL)
together, largest = 0, 0
while command.poll() is None:
    sizes = tree(command.pid)
    together, largest = max(together, sum(sizes)), max(largest, *sizes)
    time.sleep(0.02)
print(f"together {together / 1e6:.0f} MB, the largest process {largest / 1e6:.0f} MB")
