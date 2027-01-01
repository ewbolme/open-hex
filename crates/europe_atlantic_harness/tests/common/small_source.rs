//! A map source of 6 x 6 hexes: a mainland with a bay in it, an island, and three sea zones.

use europe_atlantic_harness::{MapSource, MapSourceText};

/// Terrain of the small map. The bay at (2, 3) leaves one shortest land path from (2, 2) to
/// (2, 4), and the island in column 5 has no land path to the mainland.
const TERRAIN: &str = "\
~~~~~~
~~..~.
~~.^~.
~~~.~.
~~..~.
~~~~~~
";

/// Returns the small map source, which is sound.
pub fn small_source_text() -> MapSourceText {
    MapSourceText {
        legend: "\
size | 6 | 6
terrain | ~ | ocean
terrain | . | plains
terrain | ^ | mountain
owner | - | none
owner | B | major | uk
owner | N | minor | norway
sea_zone | - | none
sea_zone | w | west_sea | West Sea | open
sea_zone | e | east_channel | East Channel | open
sea_zone | c | closed_lake | Closed Lake | closed
weather_zone | t | temperate | Temperate Coast
weather_zone | k | cold | Cold Island
"
        .to_owned(),
        terrain: TERRAIN.to_owned(),
        owners: "------\n--BB-N\n--BB-N\n---B-N\n--BB-N\n------\n".to_owned(),
        sea_zones: "wwweee\nww--e-\nww--e-\nwww-e-\nww--e-\nwwweec\n".to_owned(),
        weather_zones: "tttttk\n".repeat(6),
        sites: "\
London | 2 | 2 | 10 | 3 | 2 | 4 | 5 | 0 | 1
- | 5 | 4 | 0 | 0 | 0 | 0 | 2 | 1 | 0
"
        .to_owned(),
        lines: "\
rail | bay_line | - | - | London ; 2,4
road | island_road | - | - | 5,1 ; 5,3
"
        .to_owned(),
        rivers: "2 | 1 | se\n".to_owned(),
        reference_places: "London | 51.51 | -0.13 | uk | capital\n".to_owned(),
    }
}

/// Parses a source that the test expects to be well formed.
pub fn parsed(text: &MapSourceText) -> MapSource {
    MapSource::parse(text).expect("the small map source is well formed")
}
