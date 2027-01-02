/** The Standard AI plays: one round for the memory cycles, and a whole game to its victor (G-5). */

import { measure, median } from "./measures.js";

/** Most power turns of one game; a guard against a game that does not end. */
const MOST_POWER_TURNS = 4000;

/**
 * Lets the Standard AI play power turns until the round changes or the match ends.
 *
 * @param instance - A `WasmBridgeInstance` with a live match in which every side is local.
 * @returns The status of the match afterward.
 */
export function playOneRound(instance) {
  const roundAtStart = instance.getMatchStatus().turn;
  let status = instance.playStandardAiTurn({}).status;
  while (status.turn === roundAtStart && status.victor === null) {
    status = instance.playStandardAiTurn({}).status;
  }
  return status;
}

/**
 * Lets the Standard AI play every power to the end of the match.
 *
 * @param instance - A `WasmBridgeInstance` with a live match in which every side is local.
 * @param report - The report that gets the figures of G-5 and the checks.
 * @returns The status of the finished match.
 */
export function playToTheEnd(instance, report) {
  const turnTimes = [];
  let turnsWithAiError = 0;
  let status = instance.getMatchStatus();
  while (status.victor === null && turnTimes.length < MOST_POWER_TURNS) {
    const played = measure(() => instance.playStandardAiTurn({}));
    turnTimes.push(played.milliseconds);
    turnsWithAiError += played.result.ai_error === null ? 0 : 1;
    status = played.result.status;
  }
  report.note("whole game", `${turnTimes.length} AI turns, ended in round ${status.turn}`);
  report.check("the game ended with a victor", status.victor !== null, `victor ${status.victor}`);
  report.check("no AI turn reported an error", turnsWithAiError === 0, `${turnsWithAiError} turns`);
  report.figure("G-5", "median AI turn", median(turnTimes), 500, "ms");
  report.figure("G-5", "worst AI turn", Math.max(...turnTimes), 3000, "ms");
  return status;
}
