#!/usr/bin/env python3
"""Refresh the bundled UnitsDB projection, lookup index and manifest.

Usage:
    python3 scripts/refresh-data.py --dataset PATH [--producer-commit SHA] [--out-dir DIR]

`--dataset` is the unitsdb-ts producer dataset (`src/data/unitsdb.json` in a
github.com/unitsml/unitsdb-ts checkout). It is copied byte-for-byte to
`unitsdb.json`; `lookup-index.json` and `manifest.json` are derived from it.
`--producer-commit` is the unitsdb-ts commit the dataset came from. When it
is omitted the commit is read from the git repository containing `--dataset`,
provided the working-tree file is identical to the committed blob.

The script uses only the standard library. Output is deterministic: the same
dataset bytes and producer commit always produce the same three files, with
no timestamps.
"""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_OUT = ROOT / "data"
PRODUCER_REPOSITORY = "https://github.com/unitsml/unitsdb-ts"
MANIFEST_SCHEMA = "unitsdb.canonical-projection/1"

# Projection collections, in the unitsdb-ts dataset order.
COLLECTIONS = (
    "units",
    "prefixes",
    "dimensions",
    "quantities",
    "unit_systems",
    "currencies",
    "scales",
)
REQUIRED_COLLECTIONS = (
    "units",
    "prefixes",
    "dimensions",
    "quantities",
    "currencies",
    "scales",
)
# Collections whose identifiers feed the generic record_id lookup. Scales are
# addressed through scale_id instead.
RECORD_ID_COLLECTIONS = (
    "units",
    "prefixes",
    "dimensions",
    "quantities",
    "unit_systems",
    "currencies",
)

# Lookup families in the order of the `Lookup` enum in src/lib.rs.
LOOKUP_FAMILIES = (
    "unit_symbol",
    "unit_id",
    "unit_uri",
    "prefix_symbol",
    "prefix_id",
    "dimension_id",
    "quantity_id",
    "currency_code",
    "currency_numeric",
    "scale_id",
    "record_id",
)


class RefreshError(Exception):
    """The dataset cannot be projected without guessing."""


def raw_digest(data: bytes) -> str:
    return sha256(data).hexdigest()


def _identifiers(record: dict) -> list:
    return record.get("identifiers") or []


def _first_wins(records: list, table: str, keys_for_record) -> dict:
    """Map each non-null key to the [table, index] of its first record."""
    result = {}
    for index, record in enumerate(records):
        for key in keys_for_record(record):
            if key is not None and key not in result:
                result[key] = [table, index]
    return result


def build_lookup_index(dataset: dict) -> dict:
    """Derive the lookup tables from the projected dataset.

    Every family keeps the first record that supplies a key. Keys are strings
    copied verbatim from the dataset; the dataset order of each collection
    decides collisions (for example, a current unit precedes its historic
    realizations, so the unit in force keeps its symbol).

    * unit_symbol       units.symbols[].id
    * unit_id           units.identifiers[].id (all identifier types)
    * unit_uri          units.references[].uri
    * prefix_symbol     prefixes.symbols[].ascii
    * prefix_id         prefixes.identifiers[].id
    * dimension_id      dimensions[].id
    * quantity_id       quantities.identifiers[].id
    * currency_code     currencies.identifiers[].id, type == iso4217
    * currency_numeric  currencies.identifiers[].id, type == iso4217_numeric
    * scale_id          scales.identifiers[].id
    * record_id         every identifier of units, prefixes, dimensions,
                        quantities, unit_systems and currencies (each
                        dimension's own `id` included)
    """
    units = dataset["units"]
    prefixes = dataset["prefixes"]
    dimensions = dataset["dimensions"]
    quantities = dataset["quantities"]
    currencies = dataset["currencies"]
    scales = dataset["scales"]

    index = {
        "unit_symbol": _first_wins(
            units, "units",
            lambda record: [symbol.get("id") for symbol in record.get("symbols") or []],
        ),
        "unit_id": _first_wins(
            units, "units",
            lambda record: [item.get("id") for item in _identifiers(record)],
        ),
        "unit_uri": _first_wins(
            units, "units",
            lambda record: [ref.get("uri") for ref in record.get("references") or []],
        ),
        "prefix_symbol": _first_wins(
            prefixes, "prefixes",
            lambda record: [symbol.get("ascii") for symbol in record.get("symbols") or []],
        ),
        "prefix_id": _first_wins(
            prefixes, "prefixes",
            lambda record: [item.get("id") for item in _identifiers(record)],
        ),
        "dimension_id": _first_wins(
            dimensions, "dimensions",
            lambda record: [record.get("id")],
        ),
        "quantity_id": _first_wins(
            quantities, "quantities",
            lambda record: [item.get("id") for item in _identifiers(record)],
        ),
        "currency_code": _first_wins(
            currencies, "currencies",
            lambda record: [
                item.get("id") for item in _identifiers(record)
                if item.get("type") == "iso4217"
            ],
        ),
        "currency_numeric": _first_wins(
            currencies, "currencies",
            lambda record: [
                item.get("id") for item in _identifiers(record)
                if item.get("type") == "iso4217_numeric"
            ],
        ),
        "scale_id": _first_wins(
            scales, "scales",
            lambda record: [item.get("id") for item in _identifiers(record)],
        ),
    }

    record_id = {}
    for table in RECORD_ID_COLLECTIONS:
        if table not in dataset:
            continue
        for index_in_table, record in enumerate(dataset[table]):
            keys = [record.get("id")] + [
                item.get("id") for item in _identifiers(record)
            ]
            for key in keys:
                if key is not None and key not in record_id:
                    record_id[key] = [table, index_in_table]
    index["record_id"] = record_id
    return index


def _is_array_index(key: str) -> bool:
    """Whether `key` is an ECMAScript canonical array index."""
    if not key or not all("0" <= ch <= "9" for ch in key):
        return False
    if len(key) > 1 and key[0] == "0":
        return False
    return int(key) < 0xFFFFFFFF


def _key_order(keys) -> list:
    """JSON.stringify object key order: array indices ascending, then others.

    Other keys keep the lexicographic (UTF-16 code unit) order they were
    inserted in.
    """
    index_keys = sorted((key for key in keys if _is_array_index(key)), key=int)
    other_keys = sorted(
        (key for key in keys if not _is_array_index(key)),
        key=lambda key: key.encode("utf-16-be"),
    )
    return index_keys + other_keys


def serialize_lookup_index(index: dict) -> bytes:
    """Serialize the lookup index the way the bundled asset is written.

    Compact JSON with families in `LOOKUP_FAMILIES` order and object keys in
    JSON.stringify enumeration order, plus a trailing newline.
    """

    def dump(value) -> str:
        return json.dumps(value, ensure_ascii=False, separators=(",", ":"))

    families = []
    for family in LOOKUP_FAMILIES:
        entries = index[family]
        body = ",".join(
            f"{dump(key)}:[{dump(entries[key][0])},{entries[key][1]}]"
            for key in _key_order(entries)
        )
        families.append(f"{dump(family)}:{{{body}}}")
    return ("{" + ",".join(families) + "}\n").encode("utf-8")


def build_manifest(dataset: dict, producer_commit: str,
                   dataset_bytes: bytes, index_bytes: bytes,
                   index: dict) -> dict:
    tables = {
        table: len(dataset[table])
        for table in COLLECTIONS
        if table in dataset
    }
    return {
        "schema": MANIFEST_SCHEMA,
        "producer": {
            "repository": PRODUCER_REPOSITORY,
            "commit": producer_commit,
        },
        "asset_sha256": {
            "unitsdb.json": raw_digest(dataset_bytes),
            "lookup-index.json": raw_digest(index_bytes),
        },
        "tables": tables,
        "lookup_keys": {
            family: len(index[family]) for family in LOOKUP_FAMILIES
        },
    }


def serialize_manifest(manifest: dict) -> bytes:
    return (json.dumps(manifest, indent=2, ensure_ascii=False) + "\n").encode("utf-8")


def resolve_producer_commit(dataset_path: Path, dataset_bytes: bytes) -> str:
    """Read the producer commit from the git checkout holding the dataset."""
    directory = dataset_path.resolve().parent
    try:
        commit = subprocess.check_output(
            ["git", "-C", str(directory), "rev-parse", "HEAD"],
            text=True, stderr=subprocess.PIPE,
        ).strip()
        relative = dataset_path.resolve().relative_to(
            Path(subprocess.check_output(
                ["git", "-C", str(directory), "rev-parse", "--show-toplevel"],
                text=True, stderr=subprocess.PIPE,
            ).strip())
        )
        committed = subprocess.check_output(
            ["git", "-C", str(directory), "show", f"HEAD:{relative.as_posix()}"],
            stderr=subprocess.PIPE,
        )
    except (OSError, subprocess.CalledProcessError, ValueError) as error:
        raise RefreshError(
            "cannot establish the producer commit from git; pass --producer-commit "
            f"({error})"
        ) from error
    if committed != dataset_bytes:
        raise RefreshError(
            f"{dataset_path} differs from its committed version at HEAD {commit}; "
            "commit it first or pass --producer-commit"
        )
    if len(commit) != 40:
        raise RefreshError(f"unexpected producer commit {commit!r}")
    return commit


def validate_dataset(dataset) -> None:
    if not isinstance(dataset, dict):
        raise RefreshError("dataset must be a JSON object")
    for collection in REQUIRED_COLLECTIONS:
        if not isinstance(dataset.get(collection), list):
            raise RefreshError(f"dataset is missing the {collection} collection")
    for collection in COLLECTIONS:
        records = dataset.get(collection)
        if records is not None and not isinstance(records, list):
            raise RefreshError(f"dataset collection {collection} is not a list")
        for record in records or []:
            if not isinstance(record, dict):
                raise RefreshError(f"dataset collection {collection} has a non-object record")


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--dataset", required=True, type=Path,
                        help="unitsdb-ts src/data/unitsdb.json")
    parser.add_argument("--producer-commit",
                        help="unitsdb-ts commit the dataset came from "
                             "(default: HEAD of the dataset's git checkout)")
    parser.add_argument("--out-dir", type=Path, default=DEFAULT_OUT,
                        help="output directory (default: data/ of this repository)")
    args = parser.parse_args(argv)

    dataset_bytes = args.dataset.resolve().read_bytes()
    try:
        dataset = json.loads(dataset_bytes)
    except json.JSONDecodeError as error:
        raise RefreshError(f"{args.dataset} is not valid JSON: {error}") from error
    validate_dataset(dataset)

    commit = args.producer_commit or resolve_producer_commit(args.dataset, dataset_bytes)
    if len(commit) != 40 or any(ch not in "0123456789abcdef" for ch in commit):
        raise RefreshError(f"producer commit {commit!r} is not a full lowercase sha1")

    index = build_lookup_index(dataset)
    index_bytes = serialize_lookup_index(index)
    manifest = build_manifest(dataset, commit, dataset_bytes, index_bytes, index)
    manifest_bytes = serialize_manifest(manifest)

    out = args.out_dir.resolve()
    out.mkdir(parents=True, exist_ok=True)
    (out / "unitsdb.json").write_bytes(dataset_bytes)
    (out / "lookup-index.json").write_bytes(index_bytes)
    (out / "manifest.json").write_bytes(manifest_bytes)

    print(" ".join(f"{table}={count}" for table, count in manifest["tables"].items()))
    print(" ".join(f"{family}={count}" for family, count in manifest["lookup_keys"].items()))
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except RefreshError as error:
        print(f"refresh failed: {error}", file=sys.stderr)
        sys.exit(1)
