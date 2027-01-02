/** The turn of a person in the story of G-1: a view, a legal and an illegal order (G-3, G-4). */

import { send, sendAccepted, stateHash } from "./envelope.js";
import { findLegalMove, illegalJumpOf } from "./ground_orders.js";
import { measure } from "./measures.js";
import { readAfterOrder, readWholeMapTwice } from "./render_reads.js";

/** Reads the view of the side whose power is active, as the client of that side would. */
function readOwnView(instance, sideId, report) {
  const { view } = sendAccepted(instance, { op: "get_fow_view", side_id: sideId }, "fow_view");
  const ownUnits = Object.keys(view.friendly_ground_units).length;
  report.note("FowView", `side ${view.viewing_side}, ${ownUnits} own ground units, ${view.hexes.length} hexes`);
  report.check("the view is the view of the side asked for", view.viewing_side === sideId);
  return view;
}

/** Sends an order that no rule allows and checks that nothing changed. */
function tryIllegalOrder(instance, legalMove, report) {
  const hashBefore = stateHash(instance);
  const refused = send(instance, { op: "apply_action", action: illegalJumpOf(legalMove) });
  report.check(
    "an illegal order is refused and changes nothing",
    refused.kind === "error" && stateHash(instance) === hashBefore,
    refused.kind === "error" ? `code ${refused.error.code}` : `answer ${refused.kind}`
  );
}

/** Checks one legal order and applies it, as a client does when a person drops a unit (G-4). */
function applyLegalOrder(instance, legalMove, report) {
  const ordered = measure(() => {
    sendAccepted(instance, { op: "validate_action", action: legalMove }, "validation_ok");
    return sendAccepted(instance, { op: "apply_action", action: legalMove }, "action_applied");
  });
  report.figure("G-4", "validate and apply one ground move", ordered.milliseconds, 100, "ms");
}

/**
 * Plays the orders of a person for the active power and leaves the turn open.
 *
 * @param instance - A `WasmBridgeInstance` whose match stands at the start of a turn.
 * @param report - The report that gets the figures of G-3 and G-4 and the checks.
 * @returns {boolean} Whether an order was applied, so that the open turn holds a draft.
 */
export function playPersonOrders(instance, report) {
  const sideId = instance.getMatchStatus().active_side_id;
  readOwnView(instance, sideId, report);
  const held = readWholeMapTwice(instance, sideId, report);
  sendAccepted(instance, { op: "begin_stage2" }, "stage2_started");
  const { view } = sendAccepted(instance, { op: "finish_stage2" }, "stage2_finished");
  const legalMove = findLegalMove(instance, view);
  report.check("the active power has a unit that may move", legalMove !== null);
  if (legalMove === null) {
    return false;
  }
  tryIllegalOrder(instance, legalMove, report);
  applyLegalOrder(instance, legalMove, report);
  readAfterOrder(instance, sideId, held, report);
  return true;
}
