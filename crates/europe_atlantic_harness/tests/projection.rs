//! The projection from latitude and longitude to the grid, and the frame of the American coast
//! block (design §2.3.1, goal G-3).

#![cfg(not(target_arch = "wasm32"))]

use europe_atlantic_harness::{GridPosition, american_block_position, project};

/// Checks the projection against positions worked out separately from the design's constants.
#[test]
fn project_gives_the_grid_position_of_known_places() {
    let expected_positions = [
        ("the projection's origin", 52.0, 15.0, 116, 51),
        ("London", 51.51, -0.13, 90, 50),
        ("Madrid", 40.42, -3.70, 76, 75),
        ("Budapest", 47.50, 19.04, 124, 62),
        ("Moscow", 55.76, 37.62, 152, 37),
        ("Leningrad", 59.93, 30.34, 138, 30),
        ("Murmansk", 68.97, 33.08, 136, 7),
        ("Tripoli", 32.89, 13.19, 112, 98),
        ("Tunis", 36.81, 10.18, 105, 88),
        ("Baku", 40.41, 49.87, 189, 64),
    ];
    for (place, latitude, longitude, column, row) in expected_positions {
        assert_eq!(
            project(latitude, longitude),
            GridPosition { column, row },
            "{place}"
        );
    }
}

/// Checks that a place west of the window is reported where it is, not moved to the edge.
#[test]
fn project_gives_a_negative_column_to_a_place_across_the_atlantic() {
    assert_eq!(project(40.71, -74.01).column, -33);
}

/// Checks the block's frame against positions worked out separately from the design's rule.
#[test]
fn american_block_position_gives_the_place_of_points_on_the_american_coast() {
    let expected_positions = [
        ("St. John's", 47.56, -52.71, 34, 52),
        ("Halifax", 44.65, -63.57, 20, 59),
        ("Boston", 42.36, -71.06, 10, 65),
        ("New York", 40.71, -74.01, 6, 70),
        ("Cape Hatteras", 35.25, -75.53, 4, 84),
    ];
    for (place, latitude, longitude, column, row) in expected_positions {
        assert_eq!(
            american_block_position(latitude, longitude),
            GridPosition { column, row },
            "{place}"
        );
    }
}
