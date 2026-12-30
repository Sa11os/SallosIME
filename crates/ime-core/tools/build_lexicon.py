"""Rebuild SallosIME's embedded dictionary using Python 3.10+ (standard library only).
Source archives are data only. No package installation or extraction to disk.
"""
import argparse
from collections import defaultdict
import hashlib
import io
import json
import math
import pathlib
import re
import struct
import tarfile
import unicodedata
import urllib.request
import zipfile

OUT = pathlib.Path(__file__).resolve().parent.parent / "data"
MASK = 0xffffffff


def fetch(path, sha256, source_dir):
    filename = path.split("/")[-1]
    if source_dir:
        data = (source_dir / filename).read_bytes()
    else:
        url = "https://files.pythonhosted.org/packages/" + path
        with urllib.request.urlopen(url, timeout=60) as response:
            data = response.read()
    if hashlib.sha256(data).hexdigest() != sha256:
        raise ValueError(f"Invalid digest for {filename}")
    return io.BytesIO(data)


def sources(source_dir):
    pinyin = fetch(
        "b9/7b/4cabc76fcc21c3c7d5c671d8783984d30ac9d3bb387c4ba784fca3cdfa3a/pypinyin-0.55.0-py2.py3-none-any.whl",
        "d53b1e8ad2cdb815fb2cb604ed3123372f5a28c6f447571244aca36fc62a286f",
        source_dir,
    )
    jieba = fetch(
        "c6/cb/18eeb235f833b726522d7ebed54f2278ce28ba9438e3135ab0278d9792a2/jieba-0.42.1.tar.gz",
        "055ca12f62674fafed09427f176506079bc135638a14e23e25be909131928db2",
        source_dir,
    )
    return pinyin, jieba


def normalize(sound):
    # Retain the umlaut as ASCII v while discarding tone marks.
    raw = unicodedata.normalize("NFD", sound.lower()).replace("u\u0308", "v")
    return "".join(c for c in raw if "a" <= c <= "z")


def load(source_dir):
    pinyin, jieba = sources(source_dir)
    with zipfile.ZipFile(pinyin) as archive:
        raw_chars = json.loads(archive.read("pypinyin/pinyin_dict.json"))
        raw_phrases = json.loads(archive.read("pypinyin/phrases_dict.json"))
    with tarfile.open(fileobj=jieba) as archive:
        raw_words = archive.extractfile("jieba-0.42.1/jieba/dict.txt").read().decode("utf-8")
    chars = {
        chr(int(k)): list(dict.fromkeys(normalize(sound) for sound in v.split(",")))
        for k, v in raw_chars.items() if 0x4e00 <= int(k) <= 0x9fff or k == "12295"
    }
    freqs = {}
    for line in raw_words.splitlines():
        word, count, _ = line.split()
        if 1 <= len(word) <= 10 and all(c in chars for c in word):
            freqs[word] = max(freqs.get(word, 0), int(count))
    return chars, raw_phrases, freqs


def hash_key(code):
    h = 2166136261
    for c in code:
        h = ((h ^ c) * 16777619) & MASK
    return h


def dictionary(source_dir):
    chars, phrases, freqs = load(source_dir)
    syllables = sorted({part for readings in chars.values() for part in readings if part})
    spelling = (" ".join(syllables) + "\n").encode("ascii")
    (OUT / "syllables.txt").write_bytes(spelling)
    # Keep the standalone authoring validator aligned with this snapshot.
    assets = OUT.parents[2] / "skills/sallos-ime-dictionaries/assets"
    if assets.is_dir():
        (assets / "syllables.txt").write_bytes(spelling)
        (assets / "NOTICE.txt").write_bytes((OUT / "NOTICE.txt").read_bytes())
    groups = defaultdict(dict)

    def emit(word, parts, cost, abbreviated=False):
        code = "".join(parts)
        if not 0 < len(code) <= 32 or not re.fullmatch("[a-z]+", code):
            return
        boundaries = 0
        offset = 0
        for part in parts[:-1]:
            offset += len(part)
            boundaries |= 1 << offset
        # Use the strongest source for duplicate entries, with full spellings winning ties.
        key = (word, boundaries)
        record = (cost, abbreviated)
        bucket = groups[code.encode("ascii")]
        if key not in bucket or bucket[key] > record:
            bucket[key] = record

    def add(word, parts, frequency):
        if not all(parts):
            return
        cost = round(100 * math.log(60_000_000 / frequency))
        # Single n/m serve primarily as initials. Keep standalone nasal readings available.
        if len(parts) == 1 and parts[0] in ("m", "n"):
            emit(word, parts, cost + 2700)
            return
        emit(word, parts, cost)
        if word[0] not in chars:
            return
        initials = [part[0] for part in parts]
        emit(word, initials, cost + 2300, True)
        if len(parts) >= 2 and frequency >= 1000:
            emit(word, parts[:-1] + initials[-1:], cost + 1850, True)
            emit(word, initials[:1] + parts[1:], cost + 1850, True)

    for word, readings in chars.items():
        for index, reading in enumerate(readings):
            # Rare secondary readings should remain reachable without overwhelming common words.
            add(word, [reading], max(1, freqs.get(word, 1) // (100 if index else 1)))
    for word, count in freqs.items():
        if len(word) < 2 or count < 4:
            continue
        if word in phrases:
            readings = [normalize(sounds[0]) for sounds in phrases[word]]
        else:
            readings = [chars[c][0] for c in word]
        if len(readings) == len(word):
            add(word, readings, count)
    for line in (OUT / "local.tsv").read_text(encoding="utf-8").splitlines():
        if line and not line.startswith("#"):
            word, syllables, weight = line.split("\t")
            add(word, syllables.split(), int(weight))
    return groups


def write(groups):
    # Header = mask, maximum key length, then one absolute u32 offset per hash slot.
    slots = 1 << (len(groups) * 3 // 2).bit_length()
    data = bytearray(8 + 4 * slots)
    struct.pack_into("<II", data, 0, slots - 1, max(map(len, groups)))
    unique = set()
    records = 0
    for code, items in sorted(groups.items()):
        slot = hash_key(code) & (slots - 1)
        while struct.unpack_from("<I", data, 8 + 4 * slot)[0]:
            slot = (slot + 1) & (slots - 1)
        struct.pack_into("<I", data, 8 + 4 * slot, len(data))
        rows = sorted((cost, word, cuts, abbr) for (word, cuts), (cost, abbr) in items.items())
        # Keep every full spelling and a bounded set of high-frequency shortcuts.
        full = [row for row in rows if not row[3]]
        short = [row for row in rows if row[3]][:96]
        data += bytes([len(code)]) + code + struct.pack("<H", len(full) + len(short))
        for cost, word, cuts, _ in sorted(full + short):
            raw = word.encode("utf-8")
            data += struct.pack("<HIB", cost, cuts, len(raw)) + raw
            unique.add(word)
            records += 1
    (OUT / "pinyin.bin").write_bytes(data)
    print(f"{sum(len(w)==1 for w in unique)} characters, {sum(len(w)>1 for w in unique)} phrases, "
          f"{len(groups)} keys, {records} records, {len(data):,} bytes")
    print("SHA256", hashlib.sha256(data).hexdigest())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--source-dir", type=pathlib.Path, help="Read both archives offline from this directory")
    write(dictionary(parser.parse_args().source_dir))
