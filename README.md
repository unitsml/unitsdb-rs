# UnitsDB for Rust

The package embeds the source-pinned UnitsDB dataset (UnitsDB v2.2.12,
schema 2.3.0, projected by unitsdb-ts at
`dcf498fde11345f8a5059107c54ebf1e24ba5dbd`) and the lookup results from its
TypeScript producer. `data/manifest.json` records the producer revision,
SHA-256 seals, collection sizes, and lookup inventory.

Use `unitsdb_rs::records(Collection::Units)` to enumerate records, and
`unitsdb_rs::find(Lookup::UnitSymbol, "m")` to look up a unit. The bundled
collections are `Units`, `Prefixes`, `Dimensions`, `Quantities`,
`UnitSystems`, `Currencies`, and `Scales`. Records keep conversion factors
and other decimal strings as supplied by the source: level units carry their
`logarithmic_conversion`, units carry `canonical_conversion` root units and
`iec-62720` and `ucum` identifiers, and prefixes carry `ucum` identifiers.
Unknown keys return `None`. Currency alpha codes ignore ASCII case, and
numeric codes use their three-digit strings.

## Refreshing the bundled dataset

`data/unitsdb.json` is the unitsdb-ts producer dataset copied byte-for-byte.
`data/lookup-index.json` and `data/manifest.json` are derived from it by
`scripts/refresh-data.py` (Python 3 standard library only):

```sh
python3 scripts/refresh-data.py \
  --dataset ../unitsdb-ts/src/data/unitsdb.json \
  --producer-commit "$(git -C ../unitsdb-ts rev-parse HEAD)"
```

`--producer-commit` is optional when `--dataset` is a committed file in a git
checkout: the script reads `HEAD` and refuses if the working-tree dataset
differs from the committed blob. The script writes all three files under
`data/` (override with `--out-dir`); the output is deterministic, with no
timestamps. Run `cargo test --locked --all-targets` after refreshing: the
tests assert the manifest counts and SHA-256 seals match the bundled files
and pin the release provenance.

The lookup index keeps the first record that supplies a key, in dataset
order: `unit_symbol` (`symbols[].id`), `unit_id` (`identifiers[].id`),
`unit_uri` (`references[].uri`), `prefix_symbol` (`symbols[].ascii`),
`prefix_id`, `dimension_id`, `quantity_id`, `currency_code`,
`currency_numeric`, `scale_id`, and `record_id` (identifiers across units,
prefixes, dimensions, quantities, unit systems, and currencies). Historic
unit realizations follow the unit in force, so the current unit keeps its
symbol.
