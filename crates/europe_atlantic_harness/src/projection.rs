//! Lambert conformal conic projection that relates a latitude and longitude to the map grid.

use std::f64::consts::FRAC_PI_4;

use crate::map_frame::LAST_AMERICAN_COLUMN;

/// Radius of the sphere that stands for the Earth.
const EARTH_RADIUS_KM: f64 = 6371.0;
/// Latitudes, in degrees north, at which the projection keeps true scale.
const STANDARD_PARALLELS: [f64; 2] = [40.0, 60.0];
/// Latitude, in degrees north, of the projection's origin.
const ORIGIN_LATITUDE: f64 = 52.0;
/// Longitude, in degrees east, of the projection's origin.
const ORIGIN_LONGITUDE: f64 = 15.0;

/// Distance between the centres of neighbouring columns.
const COLUMN_SPACING_KM: f64 = 38.97;
/// Distance between the centres of neighbouring hexes of one column.
const ROW_SPACING_KM: f64 = 45.0;
/// Column whose hex centres lie [`BASE_COLUMN_EAST_KM`] east of the origin.
const BASE_COLUMN: f64 = 60.0;
/// Distance of the base column from the origin; negative because it lies to the west.
const BASE_COLUMN_EAST_KM: f64 = -2200.0;
/// Distance of the centre of row 0 in an even column north of the origin.
const TOP_ROW_NORTH_KM: f64 = 2300.0;

/// Column that the American coast block gives to its base longitude.
const AMERICAN_BASE_COLUMN: f64 = LAST_AMERICAN_COLUMN as f64;
/// Base longitude of the American coast block, in degrees east.
const AMERICAN_BASE_LONGITUDE: f64 = -52.0;
/// Columns per degree of longitude in the American coast block.
const AMERICAN_COLUMNS_PER_DEGREE: f64 = 1.3;

/// Position on the hex grid, which may lie outside the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridPosition {
    /// Column, counted eastward from the west edge of the map.
    pub column: i32,
    /// Row, counted southward from the north edge of the map.
    pub row: i32,
}

impl GridPosition {
    /// Returns the centre of the hex; the centres of odd columns lie half a row further south.
    fn centre(self) -> PlanePoint {
        PlanePoint {
            east_km: (f64::from(self.column) - BASE_COLUMN) * COLUMN_SPACING_KM
                + BASE_COLUMN_EAST_KM,
            north_km: TOP_ROW_NORTH_KM
                - (f64::from(self.row) + column_shift(self.column)) * ROW_SPACING_KM,
        }
    }
}

/// Point of the projection plane, measured from the projection's origin.
#[derive(Debug, Clone, Copy)]
struct PlanePoint {
    /// Distance east of the origin.
    east_km: f64,
    /// Distance north of the origin.
    north_km: f64,
}

impl PlanePoint {
    /// Returns the distance to another point.
    fn distance_km(self, other: Self) -> f64 {
        (self.east_km - other.east_km).hypot(self.north_km - other.north_km)
    }
}

/// The cone that the sphere is projected on, derived from the standard parallels.
struct Cone {
    /// Ratio of an angle on the unrolled cone to the difference in longitude.
    angle_ratio: f64,
    /// Distance from the cone's tip at which [`meridian_term`] is 1.
    unit_radius_km: f64,
}

impl Cone {
    /// Computes the cone that touches the sphere's scale at both standard parallels.
    fn new() -> Self {
        let [southern_parallel, northern_parallel] = STANDARD_PARALLELS;
        let southern_cosine = southern_parallel.to_radians().cos();
        let northern_cosine = northern_parallel.to_radians().cos();
        let angle_ratio = (southern_cosine / northern_cosine).ln()
            / (meridian_term(northern_parallel) / meridian_term(southern_parallel)).ln();
        let unit_radius_km =
            EARTH_RADIUS_KM * southern_cosine * meridian_term(southern_parallel).powf(angle_ratio)
                / angle_ratio;
        Self {
            angle_ratio,
            unit_radius_km,
        }
    }

    /// Returns the distance of a latitude from the cone's tip.
    fn radius_km(&self, latitude: f64) -> f64 {
        self.unit_radius_km / meridian_term(latitude).powf(self.angle_ratio)
    }
}

/// Returns the tangent term of the conformal conic formulas, which grows from south to north.
fn meridian_term(latitude: f64) -> f64 {
    (FRAC_PI_4 + latitude.to_radians() / 2.0).tan()
}

/// Returns how far, in rows, the hexes of a column are shifted south.
fn column_shift(column: i32) -> f64 {
    if column.rem_euclid(2) == 0 { 0.0 } else { 0.5 }
}

/// Returns the hex of one column whose centre is nearest to a point.
fn nearest_hex_of_column(point: PlanePoint, column: i32) -> GridPosition {
    let row = (TOP_ROW_NORTH_KM - point.north_km) / ROW_SPACING_KM - column_shift(column);
    GridPosition {
        column,
        row: row.round() as i32,
    }
}

/// Returns the hex whose centre is nearest to a point.
///
/// The nearest centre always lies in one of the two columns on either side of the point. Of two
/// equally near centres the western one is taken.
fn nearest_hex(point: PlanePoint) -> GridPosition {
    let column = BASE_COLUMN + (point.east_km - BASE_COLUMN_EAST_KM) / COLUMN_SPACING_KM;
    let western_hex = nearest_hex_of_column(point, column.floor() as i32);
    let eastern_hex = nearest_hex_of_column(point, column.ceil() as i32);
    if point.distance_km(eastern_hex.centre()) < point.distance_km(western_hex.centre()) {
        eastern_hex
    } else {
        western_hex
    }
}

/// Projects a position in degrees (north and east positive) to the nearest hex of the grid.
///
/// The result is not limited to the map: a position outside the Europe window gives a column
/// outside `40..=191` or a row outside `0..=107`.
pub fn project(latitude: f64, longitude: f64) -> GridPosition {
    let cone = Cone::new();
    let radius_km = cone.radius_km(latitude);
    let angle = cone.angle_ratio * (longitude - ORIGIN_LONGITUDE).to_radians();
    nearest_hex(PlanePoint {
        east_km: radius_km * angle.sin(),
        north_km: cone.radius_km(ORIGIN_LATITUDE) - radius_km * angle.cos(),
    })
}

/// Places a position in degrees (north and east positive) in the American coast block.
///
/// The block has its own frame: the column grows by 1.3 per degree of longitude up to column 35
/// at 52° W, and the row is the one that the projection gives `latitude` at column 60. The result
/// is the nearest hex and is not limited to the block's columns `0..=35`.
pub fn american_block_position(latitude: f64, longitude: f64) -> GridPosition {
    let column =
        AMERICAN_BASE_COLUMN + AMERICAN_COLUMNS_PER_DEGREE * (longitude - AMERICAN_BASE_LONGITUDE);
    let cone = Cone::new();
    // Latitudes near the pole do not reach column 60; they take the row of the cone's tip.
    let squared_drop = (cone.radius_km(latitude).powi(2) - BASE_COLUMN_EAST_KM.powi(2)).max(0.0);
    nearest_hex(PlanePoint {
        east_km: (column - BASE_COLUMN) * COLUMN_SPACING_KM + BASE_COLUMN_EAST_KM,
        north_km: cone.radius_km(ORIGIN_LATITUDE) - squared_drop.sqrt(),
    })
}
