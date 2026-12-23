#!/usr/bin/env python3
"""Compares the Bedrock item tags of `crates/hybrid-bedrock/src/recipes.rs` (`BEDROCK_TAGS`)
with a dump of a Bedrock release's item tags (a JSON object: tag -> item names, dumped from
the Bedrock Dedicated Server of that release).

    python3 tools/bedrock-data/check_item_tags.py <item_tags.json>

Exits with 1 and names every tag whose items differ.
"""

import json
import pathlib
import re
import sys

RECIPES = pathlib.Path(__file__).resolve().parents[2] / 'crates/hybrid-bedrock/src/recipes.rs'


def ours():
    text = RECIPES.read_text()
    table = text[text.index('const BEDROCK_TAGS'):]
    table = table[:table.index('\n];')]
    tags = {}
    for m in re.finditer(r'\(\s*"([^"]+)",\s*&\[(.*?)\],?\s*\)', table, re.S):
        tags[m.group(1)] = set(re.findall(r'"([^"]+)"', m.group(2)))
    return tags


def main():
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], encoding='utf-8') as f:
        dump = json.load(f)
    bad = 0
    for tag, items in ours().items():
        theirs = set(dump.get(tag, ()))
        if items != theirs:
            bad += 1
            print(f'{tag}: missing {sorted(theirs - items)}, extra {sorted(items - theirs)}')
    if bad:
        sys.exit(1)
    print(f'{len(ours())} tags match')


if __name__ == '__main__':
    main()
