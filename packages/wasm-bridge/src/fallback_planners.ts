/**
 * The way from a transport module to the planners of the Standard AI (design §2.5.3). The ready
 * policy is a separate entry of the package and gets nothing but the module object, so the
 * planners of each module are kept here, out of the module's public shape.
 */

import type { TransportModule, WasmBridgeInstance } from "./bridge_types.js";

/** The two planner methods of an instance. */
export type FallbackPlanners = Pick<
  WasmBridgeInstance,
  "planStrategicFallback" | "planTheaterFallback"
>;

/** Returns the planners of a module's newest handle, or `null` when none can be called. */
type FindPlanners = () => FallbackPlanners | null;

/** The finder of each transport module; an entry goes away with its module. */
const plannerFinders = new WeakMap<TransportModule, FindPlanners>();

/**
 * Notes how the planners of a new transport module are found.
 *
 * @param transportModule - A module object of `createTransportModule`.
 * @param findPlanners - Returns the instance of the module's newest handle while that instance
 *   is live and current, otherwise `null`.
 */
export function registerFallbackPlanners(
  transportModule: TransportModule,
  findPlanners: FindPlanners
): void {
  plannerFinders.set(transportModule, findPlanners);
}

/**
 * Finds the planners that a policy over `transportModule` may call now.
 *
 * @param transportModule - The module object that the policy was made with.
 * @returns The planners on the instance of the module's newest handle; `null` when that instance
 *   is dead, freed or replaced, when the module has given out no handle yet, and for an object
 *   that `createTransportModule` did not make.
 */
export function fallbackPlannersOf(transportModule: TransportModule): FallbackPlanners | null {
  return plannerFinders.get(transportModule)?.() ?? null;
}
