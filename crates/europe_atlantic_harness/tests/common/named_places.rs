//! The named places of design §2.3.2 with their real positions, written down independently of the
//! harness's reference table.

use scenario_schema::NationId;

use super::{major, minor};

/// The six major powers of the scenario.
pub const MAJOR_POWERS: [&str; 6] = ["france", "germany", "italy", "uk", "usa", "ussr"];

/// The four places in the American coast block, which has its own frame.
pub const AMERICAN_PORTS: [&str; 4] = ["Halifax", "New York", "Washington", "Norfolk"];

/// A required place: name, owner, whether it is the capital, degrees north, degrees east.
pub type NamedPlace = (&'static str, &'static str, bool, f64, f64);

/// Refers to the owner of a named place as a major power or a minor nation.
pub fn nation(owner: &str) -> NationId {
    if MAJOR_POWERS.contains(&owner) {
        major(owner)
    } else {
        minor(owner)
    }
}

/// Every place of the design's table.
pub const NAMED_PLACES: [NamedPlace; 68] = [
    ("London", "uk", true, 51.51, -0.13),
    ("Scapa Flow", "uk", false, 58.9, -3.05),
    ("Liverpool", "uk", false, 53.41, -2.98),
    ("Belfast", "uk", false, 54.6, -5.93),
    ("Gibraltar", "uk", false, 36.14, -5.35),
    ("Malta", "uk", false, 35.9, 14.51),
    ("Halifax", "uk", false, 44.65, -63.57),
    ("Alexandria", "uk", false, 31.2, 29.92),
    ("Cairo", "uk", false, 30.04, 31.24),
    ("Suez", "uk", false, 29.97, 32.55),
    ("Paris", "france", true, 48.86, 2.35),
    ("Brest", "france", false, 48.39, -4.49),
    ("Marseille", "france", false, 43.3, 5.37),
    ("Lyon", "france", false, 45.76, 4.84),
    ("Algiers", "france", false, 36.75, 3.06),
    ("Tunis", "france", false, 36.81, 10.18),
    ("Casablanca", "france", false, 33.57, -7.59),
    ("Beirut", "france", false, 33.89, 35.5),
    ("Berlin", "germany", true, 52.52, 13.4),
    ("Hamburg", "germany", false, 53.55, 9.99),
    ("Kiel", "germany", false, 54.32, 10.14),
    ("Essen", "germany", false, 51.46, 7.01),
    ("Munich", "germany", false, 48.14, 11.58),
    ("Vienna", "germany", false, 48.21, 16.37),
    ("Prague", "germany", false, 50.08, 14.44),
    ("Koenigsberg", "germany", false, 54.71, 20.51),
    ("Rome", "italy", true, 41.9, 12.5),
    ("Milan", "italy", false, 45.46, 9.19),
    ("Naples", "italy", false, 40.85, 14.27),
    ("Taranto", "italy", false, 40.47, 17.24),
    ("Tirana", "italy", false, 41.33, 19.82),
    ("Tripoli", "italy", false, 32.89, 13.19),
    ("Benghazi", "italy", false, 32.12, 20.09),
    ("Tobruk", "italy", false, 32.08, 23.96),
    ("Moscow", "ussr", true, 55.76, 37.62),
    ("Leningrad", "ussr", false, 59.93, 30.34),
    ("Kiev", "ussr", false, 50.45, 30.52),
    ("Minsk", "ussr", false, 53.9, 27.56),
    ("Stalingrad", "ussr", false, 48.71, 44.51),
    ("Sevastopol", "ussr", false, 44.62, 33.53),
    ("Murmansk", "ussr", false, 68.97, 33.08),
    ("Baku", "ussr", false, 40.41, 49.87),
    ("Arkhangelsk", "ussr", false, 64.54, 40.54),
    ("Washington", "usa", true, 38.91, -77.04),
    ("New York", "usa", false, 40.71, -74.01),
    ("Norfolk", "usa", false, 36.85, -76.29),
    ("Warsaw", "poland", true, 52.23, 21.01),
    ("Bratislava", "slovakia", true, 48.15, 17.11),
    ("Oslo", "norway", true, 59.91, 10.75),
    ("Narvik", "norway", false, 68.44, 17.43),
    ("Copenhagen", "denmark", true, 55.68, 12.57),
    ("Reykjavik", "iceland", true, 64.15, -21.94),
    ("Amsterdam", "netherlands", true, 52.37, 4.9),
    ("Brussels", "belgium", true, 50.85, 4.35),
    ("Stockholm", "sweden", true, 59.33, 18.07),
    ("Bern", "switzerland", true, 46.95, 7.45),
    ("Madrid", "spain", true, 40.42, -3.7),
    ("Lisbon", "portugal", true, 38.72, -9.14),
    ("Dublin", "ireland", true, 53.35, -6.26),
    ("Helsinki", "finland", true, 60.17, 24.94),
    ("Riga", "baltic_states", true, 56.95, 24.11),
    ("Bucharest", "romania", true, 44.43, 26.1),
    ("Budapest", "hungary", true, 47.5, 19.04),
    ("Sofia", "bulgaria", true, 42.7, 23.32),
    ("Belgrade", "yugoslavia", true, 44.79, 20.45),
    ("Athens", "greece", true, 37.98, 23.73),
    ("Ankara", "turkey", true, 39.93, 32.86),
    ("Istanbul", "turkey", false, 41.01, 28.98),
];

/// Lists the named places in the American coast block.
pub fn american_places() -> impl Iterator<Item = NamedPlace> {
    let is_american = |place: &NamedPlace| AMERICAN_PORTS.contains(&place.0);
    NAMED_PLACES.into_iter().filter(is_american)
}
