/** Finds the orders of the person's turn: a ground move that the engine accepts, and one it refuses. */

import { send } from "./envelope.js";

/** Steps to every hex that can touch a hex, whatever the layout of the grid. */
const NEARBY_STEPS = [-1, 0, 1].flatMap((stepX) => [-1, 0, 1].map((stepY) => ({ stepX, stepY })));
/** Most units asked before the search gives up. */
const MOST_UNITS_TRIED = 200;

/** Writes the order that moves `unitId` along `path`. */
function moveOrder(unitId, path) {
  return { domain: "ground", action: { kind: "move_unit", unit_id: unitId, path } };
}

/** Lists the moves of one unit on land to every hex next to it. */
function movesOfUnit(unit) {
  if (unit.location.kind !== "land_hex") {
    return [];
  }
  const { x, y } = unit.location.coord;
  return NEARBY_STEPS.filter(({ stepX, stepY }) => stepX !== 0 || stepY !== 0).map(
    ({ stepX, stepY }) => moveOrder(unit.unit_id, [{ x: x + stepX, y: y + stepY }])
  );
}

/**
 * Finds a move of one step that the engine accepts now, by asking it as a person's client would.
 *
 * @param instance - A `WasmBridgeInstance` with a live match in its execution stage.
 * @param fowView - The view of the side whose power is active.
 * @returns The order, or `null` when none of the first units can move.
 */
export function findLegalMove(instance, fowView) {
  const units = Object.values(fowView.friendly_ground_units).slice(0, MOST_UNITS_TRIED);
  for (const order of units.flatMap(movesOfUnit)) {
    if (send(instance, { op: "validate_action", action: order }).kind === "validation_ok") {
      return order;
    }
  }
  return null;
}

/**
 * Writes an order that no rule allows: the unit of a legal move jumps across the map in one step.
 *
 * @param legalMove - An order of `findLegalMove`.
 * @returns The illegal order.
 */
export function illegalJumpOf(legalMove) {
  const [{ x, y }] = legalMove.action.path;
  return moveOrder(legalMove.action.unit_id, [{ x: x + 40, y: y + 20 }]);
}
