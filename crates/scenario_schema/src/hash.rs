//! Domain-separated streaming SHA-256 canonical bundle hasher (`REV-090`).

use std::io;

use sha2::{Digest, Sha256};

use crate::error::{ErrorCode, ScenarioError};
use crate::types::{ScenarioBundle, ScenarioBundleHash};

/// Fixed domain separator prepended before canonical compact JSON bytes.
pub(crate) const SCENARIO_BUNDLE_HASH_DOMAIN: &[u8] = b"open-hex:scenario-bundle:v1\0";

/// Local zero-dependency `std::io::Write` adapter for `sha2 0.11` (`REV-090`).
struct Sha256Writer<'a>(&'a mut Sha256);

impl io::Write for Sha256Writer<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Computes the deterministic SHA-256 digest over a canonically normalized [`ScenarioBundle`].
pub(crate) fn compute_bundle_hash(
    bundle: &ScenarioBundle,
) -> Result<ScenarioBundleHash, ScenarioError> {
    let mut hasher = Sha256::new();
    hasher.update(SCENARIO_BUNDLE_HASH_DOMAIN);
    serde_json::to_writer(Sha256Writer(&mut hasher), bundle).map_err(|_| {
        ScenarioError::new(
            ErrorCode::ParseError,
            "failed to serialize canonical scenario bundle for hashing",
        )
    })?;
    let digest: [u8; 32] = hasher.finalize().into();
    Ok(ScenarioBundleHash(digest))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use sha2::{Digest, Sha256};

    use super::{SCENARIO_BUNDLE_HASH_DOMAIN, compute_bundle_hash};
    use crate::types::{
        CalendarSpec, EconomySpec, EventsSpec, FactionsSpec, FactoryRules, MapBundle, OobSpec,
        RolesSpec, ScenarioBundle, ScenarioMeta, TechSpec, TerrainType, UnitTypesSpec, WeatherSpec,
        WeatherZoneId,
    };

    #[test]
    fn compute_bundle_hash_matches_manual_domain_separated_compact_json() {
        let bundle = ScenarioBundle {
            meta: ScenarioMeta {
                scenario_id: "test_scenario".to_owned(),
                schema_version: "1.0".to_owned(),
                ruleset_version: "1.0".to_owned(),
                canonical_hash_version: "1.0".to_owned(),
                calendar: CalendarSpec {
                    start_year: 1939,
                    start_month: 9,
                    start_day: 1,
                    days_per_round: 7,
                    max_rounds: 100,
                },
            },
            map: MapBundle {
                width: 2,
                height: 2,
                default_terrain: TerrainType::Plains,
                default_weather_zone: WeatherZoneId::new("temperate").unwrap(),
                default_sea_zone_id: None,
                sea_zones: BTreeMap::new(),
                hex_overrides: BTreeMap::new(),
            },
            weather: WeatherSpec {
                zones: BTreeMap::new(),
            },
            factions: FactionsSpec {
                sides: BTreeMap::new(),
                major_powers: BTreeMap::new(),
                minor_nations: BTreeMap::new(),
            },
            unit_types: UnitTypesSpec {
                ground: BTreeMap::new(),
                naval: BTreeMap::new(),
                air: BTreeMap::new(),
            },
            oob: OobSpec {
                command_nodes: BTreeMap::new(),
                ground_units: BTreeMap::new(),
                port_ships: BTreeMap::new(),
                task_forces: BTreeMap::new(),
                air_wings: BTreeMap::new(),
                fixed_attachments: Vec::new(),
                minor_mobilization_forces: BTreeMap::new(),
            },
            economy: EconomySpec {
                initial_stockpiles: BTreeMap::new(),
                factory_rules: FactoryRules {
                    ic_per_military_factory: 10,
                    input_recipe: BTreeMap::new(),
                    conversion_ic_cost: 50,
                    min_mobilization_bps_for_conversion: 5000,
                    new_military_factory_ic_cost: 100,
                    mine_build_ic_cost: 80,
                    infra_repair_ic_cost: 40,
                },
                deposit_hexes: BTreeMap::new(),
                convoy_routes: BTreeMap::new(),
            },
            tech: TechSpec {
                tracks: BTreeMap::new(),
                national_affinities: BTreeMap::new(),
            },
            events: EventsSpec {
                events: BTreeMap::new(),
            },
            roles: RolesSpec {
                staff_cycle: Vec::new(),
                power_roles: BTreeMap::new(),
            },
        };

        let computed = compute_bundle_hash(&bundle).unwrap();
        let json_bytes = serde_json::to_vec(&bundle).unwrap();
        let mut expected_hasher = Sha256::new();
        expected_hasher.update(SCENARIO_BUNDLE_HASH_DOMAIN);
        expected_hasher.update(&json_bytes);
        let expected: [u8; 32] = expected_hasher.finalize().into();

        assert_eq!(computed.0, expected);
        assert_eq!(computed.to_hex().len(), 64);
    }
}
