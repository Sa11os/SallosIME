"""Build and verify the public SallosIME catalog. Python 3.10+, no network."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import tempfile


def require(ok, where):
    if not ok:
        raise ValueError(where)


def encode(data):
    return (json.dumps(data, ensure_ascii=False, separators=(",", ":")) + "\n").encode()


def spelling_list(path):
    return set(path.read_text(encoding="utf-8").split())


def number(s):
    require(isinstance(s, str) and len(s) <= 32 and re.fullmatch(r"(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)", s, re.ASCII), "Invalid version")
    v = tuple(map(int, s.split(".")))
    require(max(v) < 2**64, "Version too large")
    return v


def han(ch):
    return ch == "〇" or "\u3400" <= ch <= "\u4dbf" or "\u4e00" <= ch <= "\u9fff" or 0x20000 <= ord(ch) <= 0x323af


def visible(s, size):
    return isinstance(s, str) and s.strip() and len(s) <= size and all(ch.isprintable() for ch in s)


def load(path, syllables):
    meta = json.loads(path.read_text(encoding="utf-8"))
    bounds = {"title": 40, "author": 60, "license": 80, "source": 400, "description": 180}
    require(set(meta) == set(bounds) | {"tags", "version", "id"}, f"Unexpected metadata in {path.name}")
    require(all(visible(meta[k], v) for k, v in bounds.items()), f"Invalid metadata in {path.name}")
    require(meta["id"] == path.stem and re.fullmatch("[a-z0-9]+(-[a-z0-9]+)*", path.stem) and len(path.stem) <= 48, "Invalid id")
    require(meta["source"] == "original" or meta["source"].startswith("https://"), "Source must be original or https")
    require(isinstance(meta["tags"], list) and len(meta["tags"]) <= 12 and all(visible(t, 24) for t in meta["tags"]), "Invalid tags")
    number(meta["version"])
    entries, seen = [], set()
    for row, line in enumerate(path.with_suffix(".tsv").read_text(encoding="utf-8").splitlines(), 1):
        if not line or line.startswith("#"):
            continue
        why = f"Check {path.stem}.tsv line {row}"
        parts = line.split("\t")
        require(len(parts) == 3, why)
        text, pinyin, weight = parts
        sounds = pinyin.split(" ")
        require(1 <= len(text) == len(sounds) <= 12 and all(map(han, text)), why)
        require(all(s in syllables for s in sounds) and (pinyin, text) not in seen, why)
        require(re.fullmatch("[1-9][0-9]{0,3}", weight) and int(weight) <= 1000, why)
        seen.add((pinyin, text))
        entries.append(dict(text=text, pinyin=pinyin, weight=int(weight)))
    require(0 < len(entries) <= 20000, "Word count outside limits")
    entries.sort(key=lambda e: (e["pinyin"], -e["weight"], e["text"]))
    return dict(schema=1, meta=meta, entries=entries)


def replace(path, data):
    path.parent.mkdir(exist_ok=True, parents=True)
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as t:
        t.write(data)
    try:
        Path(t.name).replace(path)
    finally:
        Path(t.name).unlink(missing_ok=True)


def run(root, syllables, check):
    index = root / "index.json"
    old = json.loads(index.read_bytes())["dictionaries"] if index.exists() else []
    previous = {p["meta"]["id"]: p for p in old}
    files = sorted((root / "sources").glob("*.json"))
    require(0 < len(files) <= 4096, "Missing or oversized public sources folder")
    require({p.stem for p in files} == {p.stem for p in (root / "sources").glob("*.tsv")}, "Unpaired source files")
    outputs, items = {}, []
    for path in files:
        pack = load(path, syllables)
        meta, raw = pack["meta"], encode(pack)
        require(len(raw) <= 4194304, "Pack exceeds 4 MiB")
        target = root / "packs" / (path.stem + "-" + meta["version"] + ".json")
        item = dict(meta=meta, count=len(pack["entries"]), sha256=sha256(raw).hexdigest())
        if path.stem in previous:
            before = previous[path.stem]
            require(before == item or number(before["meta"]["version"]) < number(meta["version"]), "Bump version before changing " + path.stem)
        if target.exists():
            require(target.read_bytes() == raw, "Immutable file changed: " + target.name)
        outputs[target] = raw
        items.append(item)
    outputs[index] = encode(dict(schema=1, dictionaries=items))
    require(len(outputs[index]) <= 2097152, "Catalog exceeds 2 MiB")
    for path, raw in outputs.items():
        if check:
            require(path.is_file() and path.read_bytes() == raw, "Missing or stale: " + path.name)
        elif not path.is_file() or path.read_bytes() != raw:
            replace(path, raw)
    print(f"Verified {len(items)} packs / {sum(p['count'] for p in items)} entries")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path("dictionaries"))
    parser.add_argument("--syllables", type=Path, default=Path(__file__).resolve().parents[1] / "assets/syllables.txt")
    parser.add_argument("--check", action="store_true")
    args = parser.parse_args()
    run(args.root, spelling_list(args.syllables), args.check)
