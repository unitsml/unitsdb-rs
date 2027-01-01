//! Look up records in the bundled UnitsDB projection.

use serde_json::Value;
use std::sync::OnceLock;

pub const DATASET_BYTES: &[u8] = include_bytes!("../data/unitsdb.json");
pub const MANIFEST_BYTES: &[u8] = include_bytes!("../data/manifest.json");
const INDEX_BYTES: &[u8] = include_bytes!("../data/lookup-index.json");

static DATASET: OnceLock<Value> = OnceLock::new();
static INDEX: OnceLock<Value> = OnceLock::new();

fn dataset() -> &'static Value {
    DATASET.get_or_init(|| serde_json::from_slice(DATASET_BYTES).expect("bundled UnitsDB dataset"))
}

fn index() -> &'static Value {
    INDEX.get_or_init(|| serde_json::from_slice(INDEX_BYTES).expect("bundled UnitsDB lookup index"))
}

/// A register collection in the original producer order.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Collection {
    Units,
    Prefixes,
    Dimensions,
    Quantities,
    UnitSystems,
    Currencies,
    Scales,
}

/// A published lookup key family.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Lookup {
    UnitSymbol,
    UnitId,
    UnitUri,
    PrefixSymbol,
    PrefixId,
    DimensionId,
    QuantityId,
    CurrencyCode,
    CurrencyNumeric,
    ScaleId,
    RecordId,
}

/// All records in a collection, including their original identifiers and metadata.
pub fn records(collection: Collection) -> &'static [Value] {
    let key = match collection {
        Collection::Units => "units",
        Collection::Prefixes => "prefixes",
        Collection::Dimensions => "dimensions",
        Collection::Quantities => "quantities",
        Collection::UnitSystems => "unit_systems",
        Collection::Currencies => "currencies",
        Collection::Scales => "scales",
    };
    dataset()[key].as_array().expect("bundled collection")
}

/// Find a record by its exact key. Currency alpha codes are case insensitive;
/// numeric currency codes use their canonical three-digit string.
pub fn find(kind: Lookup, key: &str) -> Option<&'static Value> {
    let kind_name = match kind {
        Lookup::UnitSymbol => "unit_symbol",
        Lookup::UnitId => "unit_id",
        Lookup::UnitUri => "unit_uri",
        Lookup::PrefixSymbol => "prefix_symbol",
        Lookup::PrefixId => "prefix_id",
        Lookup::DimensionId => "dimension_id",
        Lookup::QuantityId => "quantity_id",
        Lookup::CurrencyCode => "currency_code",
        Lookup::CurrencyNumeric => "currency_numeric",
        Lookup::ScaleId => "scale_id",
        Lookup::RecordId => "record_id",
    };
    let upper;
    let key = if kind == Lookup::CurrencyCode {
        upper = key.to_ascii_uppercase();
        upper.as_str()
    } else {
        key
    };
    let location = index().get(kind_name)?.get(key)?;
    let table = location.get(0)?.as_str()?;
    let offset = usize::try_from(location.get(1)?.as_u64()?).ok()?;
    dataset().get(table)?.get(offset)
}

/// Source release and generation metadata from the bundled dataset.
pub fn provenance() -> &'static Value {
    &dataset()["provenance"]
}

/// Names for one language, in dataset order.
pub fn names_for<'a>(record: &'a Value, lang: &str) -> Vec<&'a Value> {
    record
        .get("names")
        .and_then(Value::as_array)
        .map(|names| {
            names
                .iter()
                .filter(|name| name.get("lang").and_then(Value::as_str) == Some(lang))
                .collect()
        })
        .unwrap_or_default()
}

/// The primary name for one language: an explicit `primary` wins,
/// otherwise the first name for the language.
pub fn primary_name<'a>(record: &'a Value, lang: &str) -> Option<&'a Value> {
    let names = names_for(record, lang);
    names
        .iter()
        .find(|name| name.get("primary").and_then(Value::as_bool) == Some(true))
        .or_else(|| names.first())
        .copied()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn primary_name_falls_back_to_the_first_name() {
        let record =
            json!({"names": [{"value": "metre", "lang": "en"}, {"value": "mètre", "lang": "fr"}]});
        assert_eq!(primary_name(&record, "en").unwrap()["value"], "metre");
        assert_eq!(names_for(&record, "fr").len(), 1);
    }

    #[test]
    fn primary_name_prefers_an_explicit_primary() {
        let record = json!({"names": [{"value": "metre", "lang": "en"}, {"value": "meter", "lang": "en", "primary": true}]});
        assert_eq!(primary_name(&record, "en").unwrap()["value"], "meter");
    }

    fn manifest() -> Value {
        serde_json::from_slice(MANIFEST_BYTES).expect("bundled manifest")
    }

    /// SHA-256 (FIPS 180-4), kept in the test module so the crate adds no
    /// dependency just to seal the bundled files.
    fn sha256_hex(data: &[u8]) -> String {
        const K: [u32; 64] = [
            0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
            0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
            0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
            0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
            0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
            0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
            0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
            0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
            0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
            0xc67178f2,
        ];
        let mut state: [u32; 8] = [
            0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
            0x5be0cd19,
        ];
        let mut message = data.to_vec();
        let bit_len = (data.len() as u64).wrapping_mul(8);
        message.push(0x80);
        while message.len() % 64 != 56 {
            message.push(0);
        }
        message.extend_from_slice(&bit_len.to_be_bytes());
        for chunk in message.chunks_exact(64) {
            let mut schedule = [0u32; 64];
            for (i, word) in chunk.chunks_exact(4).enumerate() {
                schedule[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
            }
            for i in 16..64 {
                let s0 = schedule[i - 15].rotate_right(7)
                    ^ schedule[i - 15].rotate_right(18)
                    ^ (schedule[i - 15] >> 3);
                let s1 = schedule[i - 2].rotate_right(17)
                    ^ schedule[i - 2].rotate_right(19)
                    ^ (schedule[i - 2] >> 10);
                schedule[i] = schedule[i - 16]
                    .wrapping_add(s0)
                    .wrapping_add(schedule[i - 7])
                    .wrapping_add(s1);
            }
            let mut a = state[0];
            let mut b = state[1];
            let mut c = state[2];
            let mut d = state[3];
            let mut e = state[4];
            let mut f = state[5];
            let mut g = state[6];
            let mut h = state[7];
            for i in 0..64 {
                let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
                let ch = (e & f) ^ ((!e) & g);
                let temp1 = h
                    .wrapping_add(s1)
                    .wrapping_add(ch)
                    .wrapping_add(K[i])
                    .wrapping_add(schedule[i]);
                let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
                let maj = (a & b) ^ (a & c) ^ (b & c);
                let temp2 = s0.wrapping_add(maj);
                h = g;
                g = f;
                f = e;
                e = d.wrapping_add(temp1);
                d = c;
                c = b;
                b = a;
                a = temp1.wrapping_add(temp2);
            }
            for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
                *slot = slot.wrapping_add(value);
            }
        }
        state.iter().map(|word| format!("{word:08x}")).collect()
    }

    #[test]
    fn manifest_tables_match_the_bundled_dataset() {
        let manifest = manifest();
        let expected = [
            (Collection::Units, "units", 498u64),
            (Collection::Prefixes, "prefixes", 33),
            (Collection::Dimensions, "dimensions", 96),
            (Collection::Quantities, "quantities", 208),
            (Collection::UnitSystems, "unit_systems", 8),
            (Collection::Currencies, "currencies", 178),
            (Collection::Scales, "scales", 5),
        ];
        let tables = manifest["tables"].as_object().expect("manifest tables");
        assert_eq!(tables.len(), expected.len());
        for (collection, key, count) in expected {
            assert_eq!(records(collection).len() as u64, count, "{key} records");
            assert_eq!(manifest["tables"][key].as_u64(), Some(count), "{key}");
        }
        let dataset_collections = dataset()
            .as_object()
            .expect("dataset object")
            .iter()
            .filter(|(_, value)| value.is_array())
            .map(|(key, _)| key.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        let expected_collections = expected
            .iter()
            .map(|(_, key, _)| *key)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(dataset_collections, expected_collections);
        assert_eq!(provenance()["counts"], manifest["tables"]);
    }

    #[test]
    fn manifest_seals_match_the_bundled_assets() {
        let manifest = manifest();
        assert_eq!(manifest["schema"], "unitsdb.canonical-projection/1");
        assert_eq!(
            manifest["producer"]["repository"],
            "https://github.com/unitsml/unitsdb-ts"
        );
        assert_eq!(
            manifest["producer"]["commit"],
            "a1d85d528a118fbafe18efc2613e07f93109804b"
        );
        assert_eq!(
            sha256_hex(DATASET_BYTES),
            "d6c63fe77df5843d4cd6fd42b0c5e085ffd6180327ed81c46f52eeb6a673a0b1"
        );
        assert_eq!(
            sha256_hex(INDEX_BYTES),
            "dbbe56b1e19619d87f7bfcfc271672a2124fba9dbd607f65320b4adb95f76a54"
        );
        assert_eq!(
            manifest["asset_sha256"]["unitsdb.json"],
            sha256_hex(DATASET_BYTES)
        );
        assert_eq!(
            manifest["asset_sha256"]["lookup-index.json"],
            sha256_hex(INDEX_BYTES)
        );
    }

    #[test]
    fn dataset_provenance_pins_unitsdb_v2_2_13() {
        let data = &provenance()["data"];
        assert_eq!(data["repository"], "https://github.com/unitsml/unitsdb");
        assert_eq!(data["commit"], "1162623d34ff5b47433e81959d558f783860c1c2");
        assert_eq!(data["tag"], "v2.2.14");
        assert_eq!(data["schema_version"], "2.3.0");
    }

    #[test]
    fn restored_time_angle_compat_symbols_resolve() {
        for (symbol, unit_id) in [
            ("prime_min", "u:minute"),
            ("'_min", "u:minute"),
            ("dprime_s", "u:second"),
            ("\"_s", "u:second"),
        ] {
            let record = find(Lookup::UnitSymbol, symbol).expect(symbol);
            assert!(
                record["identifiers"]
                    .as_array()
                    .expect("identifiers")
                    .iter()
                    .any(|identifier| identifier["id"] == unit_id),
                "{symbol} must resolve to {unit_id}"
            );
        }
    }

    #[test]
    fn manifest_lookup_inventory_matches_the_index() {
        let manifest = manifest();
        let inventory = manifest["lookup_keys"].as_object().expect("lookup_keys");
        let families = index().as_object().expect("lookup index");
        assert_eq!(inventory.len(), 11);
        assert_eq!(inventory.len(), families.len());
        for (family, entries) in families {
            let entries = entries.as_object().expect("family entries");
            assert_eq!(
                inventory.get(family.as_str()).and_then(Value::as_u64),
                Some(entries.len() as u64),
                "{family}"
            );
            for (key, location) in entries {
                let table = location[0].as_str().expect("lookup table");
                let offset = location[1].as_u64().expect("lookup offset") as usize;
                let table_records = dataset()[table].as_array().expect("lookup table");
                assert!(
                    offset < table_records.len(),
                    "{family}/{key} points outside {table}"
                );
            }
        }
    }

    #[test]
    fn lookups_resolve_records_across_collections() {
        let metre = find(Lookup::UnitId, "NISTu1").expect("metre by unit id");
        assert_eq!(primary_name(metre, "en").unwrap()["value"], "metre");
        assert_eq!(find(Lookup::UnitSymbol, "m").unwrap(), metre);
        assert_eq!(find(Lookup::UnitId, "u:meter").unwrap(), metre);
        assert_eq!(
            find(Lookup::UnitId, "0112/2///62720#UAA726").unwrap(),
            metre
        );
        assert_eq!(
            find(Lookup::UnitUri, "http://qudt.org/vocab/unit/A").unwrap()["identifiers"][0]["id"],
            "NISTu4"
        );
        let kilo = find(Lookup::PrefixSymbol, "k").expect("kilo by prefix symbol");
        assert_eq!(kilo["identifiers"][0]["id"], "NISTp10_3");
        assert_eq!(find(Lookup::PrefixId, "NISTp10_3").unwrap(), kilo);
        assert_eq!(find(Lookup::PrefixId, "k").unwrap(), kilo);
        let mass = find(Lookup::DimensionId, "NISTd2").expect("mass dimension");
        assert_eq!(mass["id"], "NISTd2");
        assert_eq!(mass["mass"]["power"], 1);
        let frequency = find(Lookup::QuantityId, "q:frequency").expect("frequency quantity");
        assert_eq!(frequency["id"], "NISTq45");
        let euro = find(Lookup::CurrencyCode, "eur").expect("euro by alpha code");
        assert_eq!(euro["identifiers"][0]["id"], "EUR");
        assert_eq!(find(Lookup::CurrencyNumeric, "978").unwrap(), euro);
        let scale = find(Lookup::ScaleId, "logarithmic_ratio").expect("logarithmic ratio scale");
        assert_eq!(scale["identifiers"][0]["id"], "logarithmic_ratio");
        assert_eq!(find(Lookup::RecordId, "NISTu1").unwrap(), metre);
        assert_eq!(find(Lookup::RecordId, "m").unwrap(), metre);
        assert_eq!(
            find(Lookup::RecordId, "SI_base").unwrap()["short"],
            "si-base"
        );
        assert!(find(Lookup::UnitId, "missing-unit").is_none());
        assert!(find(Lookup::CurrencyCode, "ZZZ").is_none());
    }

    #[test]
    fn level_units_carry_logarithmic_conversion() {
        let decibel = find(Lookup::UnitId, "NISTu155").expect("decibel");
        assert_eq!(decibel["logarithmic_conversion"]["base"], "10");
        assert_eq!(decibel["logarithmic_conversion"]["kind"], "power");
        assert_eq!(decibel["logarithmic_conversion"]["coefficient"], "10");
        let level_units = records(Collection::Units)
            .iter()
            .filter(|record| record.get("logarithmic_conversion").is_some())
            .collect::<Vec<_>>();
        assert_eq!(level_units.len(), 7);
        let dbm = find(Lookup::UnitId, "NISTu381").expect("dBm");
        assert_eq!(
            dbm["logarithmic_conversion"]["reference_unit"]["id"],
            "NISTu14"
        );
        assert_eq!(dbm["logarithmic_conversion"]["reference_value"], "0.001");
    }

    #[test]
    fn records_expose_iec_62720_and_ucum_identifiers() {
        let count_with_type = |collection: Collection, identifier_type: &str| {
            records(collection)
                .iter()
                .filter(|record| {
                    record["identifiers"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|identifier| identifier["type"] == identifier_type)
                })
                .count()
        };
        assert_eq!(count_with_type(Collection::Units, "iec-62720"), 347);
        assert_eq!(count_with_type(Collection::Units, "ucum"), 148);
        assert_eq!(count_with_type(Collection::Prefixes, "ucum"), 24);
        let metre = records(Collection::Units)
            .iter()
            .find(|record| record["identifiers"][0]["id"] == "NISTu1")
            .expect("metre record");
        assert!(metre["identifiers"]
            .as_array()
            .unwrap()
            .iter()
            .any(|identifier| identifier["type"] == "iec-62720"
                && identifier["id"] == "0112/2///62720#UAA726"));
    }

    #[test]
    fn unit_systems_collection_is_projected() {
        let systems = records(Collection::UnitSystems);
        assert_eq!(systems.len(), 8);
        let si_base = systems
            .iter()
            .find(|record| {
                record["identifiers"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|identifier| identifier["id"] == "SI_base")
            })
            .expect("SI base unit system");
        assert_eq!(si_base["short"], "si-base");
        assert_eq!(find(Lookup::RecordId, "SI_base").unwrap(), si_base);
    }
}
