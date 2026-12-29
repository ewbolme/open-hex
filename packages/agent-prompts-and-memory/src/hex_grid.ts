/**
 * Flat-top `odd-q` hex-grid coordinate equality, cube-coordinate distance, and
 * bounded hex-ring `Set` lookups for sighting proximity scoring and frontline
 * classification (`design.md` §2.3.3–§2.3.5).
 */

import type { HexCoord } from "@open-hex/protocol-types";

/** Maximum radius explored when computing `nearestFriendlyHexDist` for sightings. */
export const MAX_SIGHTING_PROXIMITY_RADIUS = 20;

/** Clockwise cube-coordinate step deltas for walking a hex ring of radius `d`. */
const CUBE_RING_DIRECTIONS: readonly (readonly [number, number])[] = [
  [1, -1],
  [1, 0],
  [0, 1],
  [-1, 1],
  [-1, 0],
  [0, -1]
];

/**
 * Compares two `HexCoord` values strictly by `(x, y)` numeric equality.
 *
 * @param left - First hex coordinate.
 * @param right - Second hex coordinate.
 * @returns `true` when both `x` and `y` match identically.
 */
export function hexCoordsEqual(left: HexCoord, right: HexCoord): boolean {
  return left.x === right.x && left.y === right.y;
}

/**
 * Packs a `uint16` `(x, y)` hex coordinate into a unique 32-bit integer set key.
 * Precondition: `coord.x` and `coord.y` are integers in `[0, 65_535]`.
 *
 * @param coord - Hex coordinate to pack.
 * @returns Packed 32-bit integer key `(coord.x << 16) | coord.y`.
 */
export function packHexKey(coord: HexCoord): number {
  return (coord.x << 16) | coord.y;
}

/** Converts a flat-top `odd-q` offset coordinate into axial `(q, r)` coordinates. */
function oddQToAxial(coord: HexCoord): readonly [number, number] {
  const columnQ = coord.x;
  const rowR = coord.y - ((coord.x - (coord.x & 1)) >> 1);
  return [columnQ, rowR];
}

/**
 * Computes exact flat-top `odd-q` cube-coordinate hex distance between `origin` and `target`.
 *
 * @param origin - Starting hex coordinate.
 * @param target - Destination hex coordinate.
 * @returns Non-negative integer hex distance in flat-top `odd-q` geometry.
 */
export function oddQHexDistance(origin: HexCoord, target: HexCoord): number {
  const [originQ, originR] = oddQToAxial(origin);
  const [targetQ, targetR] = oddQToAxial(target);
  const originS = -originQ - originR;
  const targetS = -targetQ - targetR;
  return (
    Math.abs(originQ - targetQ) +
    Math.abs(originR - targetR) +
    Math.abs(originS - targetS)
  ) / 2;
}

/**
 * Builds a packed 32-bit integer `Set` from `coords` for $O(1)$ spatial membership checks.
 * Precondition: every coordinate has `uint16` `(x, y)` components.
 *
 * @param coords - Array of `HexCoord` anchor positions.
 * @returns Read-only `Set` of packed hex coordinate keys.
 */
export function buildHexCoordSet(coords: readonly HexCoord[]): ReadonlySet<number> {
  const coordSet = new Set<number>();
  for (let index = 0; index < coords.length; index += 1) {
    coordSet.add(packHexKey(coords[index]!));
  }
  return coordSet;
}

/**
 * Computes minimum flat-top `odd-q` hex distance from `origin` to any coordinate in `targetSet`,
 * clamped to `maxRadius` via concentric hex-ring lookups (avoiding $O(S \times F)$ scans).
 *
 * @param origin - Query hex coordinate.
 * @param targetSet - Packed integer `Set` built by `buildHexCoordSet`.
 * @param maxRadius - Inclusive maximum ring radius to explore (defaults to `20`).
 * @returns Minimum distance in `[0, maxRadius]`, or `maxRadius` when `targetSet` is empty or outside range.
 */
export function findNearestHexDistanceInSet(
  origin: HexCoord,
  targetSet: ReadonlySet<number>,
  maxRadius: number = MAX_SIGHTING_PROXIMITY_RADIUS
): number {
  if (targetSet.size === 0) {
    return maxRadius;
  }
  if (targetSet.has(packHexKey(origin))) {
    return 0;
  }

  const [originQ, originR] = oddQToAxial(origin);
  for (let radius = 1; radius <= maxRadius; radius += 1) {
    let cursorQ = originQ - radius;
    let cursorR = originR;

    for (let sideIndex = 0; sideIndex < 6; sideIndex += 1) {
      const [deltaQ, deltaR] = CUBE_RING_DIRECTIONS[sideIndex]!;
      for (let step = 0; step < radius; step += 1) {
        const offsetX = cursorQ;
        const offsetY = cursorR + ((cursorQ - (cursorQ & 1)) >> 1);
        if (
          offsetX >= 0 &&
          offsetX <= 65_535 &&
          offsetY >= 0 &&
          offsetY <= 65_535 &&
          targetSet.has((offsetX << 16) | offsetY)
        ) {
          return radius;
        }
        cursorQ += deltaQ;
        cursorR += deltaR;
      }
    }
  }

  return maxRadius;
}

/**
 * Computes minimum flat-top `odd-q` hex distance from `origin` to any coordinate in `targets`.
 *
 * @param origin - Query hex coordinate.
 * @param targets - Candidate target coordinates.
 * @returns Non-negative minimum hex distance, or `Number.POSITIVE_INFINITY` when `targets` is empty.
 */
export function findMinimumHexDistance(
  origin: HexCoord,
  targets: readonly HexCoord[]
): number {
  if (targets.length === 0) {
    return Number.POSITIVE_INFINITY;
  }
  let closest = Number.POSITIVE_INFINITY;
  for (let index = 0; index < targets.length; index += 1) {
    const distance = oddQHexDistance(origin, targets[index]!);
    if (distance < closest) {
      closest = distance;
      if (closest === 0) {
        return 0;
      }
    }
  }
  return closest;
}
