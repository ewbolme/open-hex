/**
 * What the trial shows of the wrapper itself (design §4.3.3): a restore after an exception in the
 * middle of a match, a forced fresh instance, a module of another version, and the address of the
 * `.wasm` file.
 */

import { stateHash } from "./envelope.js";
import { createFaultyLoader } from "./faulty_loader.js";
import { startMatchOnScenario } from "./match_start.js";

/** Returns the bridge error code of what `action` throws or rejects with; `null` if it succeeds. */
async function errorCodeOf(action) {
  try {
    await action();
    return null;
  } catch (thrown) {
    return thrown?.details?.code ?? `no bridge error: ${thrown}`;
  }
}

/** A match is lost to an exception and restored from the kept save with an equal state hash. */
async function restoreAfterException(bridge, archive, report) {
  const { loader, faults } = createFaultyLoader(bridge.loadRawModule);
  const runtime = bridge.createBridgeRuntime(loader);
  const instance = await runtime.initWasm();
  const localSides = startMatchOnScenario(instance, archive);
  const keptSave = instance.saveMatch();
  const hashAtSave = stateHash(instance);
  faults.throwingCall = "get_match_status";
  const codeOfTheDeadCall = await errorCodeOf(() => instance.getMatchStatus());
  const restore = runtime.createSharedRestore((freshInstance) => {
    freshInstance.loadScenario(archive);
    return freshInstance.loadMatch(keptSave, { local_sides: localSides });
  });
  const restored = await restore();
  const freshInstance = await runtime.initWasm();
  report.check("an exception out of the module kills the instance", codeOfTheDeadCall === "INSTANCE_DEAD", codeOfTheDeadCall);
  report.check(
    "the restore loads the kept save into a fresh instance with an equal state hash",
    restored.state_hash === hashAtSave && freshInstance.generation === instance.generation + 1
  );
}

/** A forced fresh instance retires the live one, and a freed instance is followed by a new one. */
async function replaceAndFree(bridge, archive, report) {
  const runtime = bridge.createBridgeRuntime(bridge.loadRawModule);
  const first = await runtime.initWasm();
  const second = await runtime.initWasm({ forceFreshInstance: true });
  const codeOfTheRetired = await errorCodeOf(() => first.getMemoryStatistics());
  report.check(
    "a forced fresh instance retires the former one",
    second.generation === first.generation + 1 && codeOfTheRetired === "INSTANCE_FREED",
    codeOfTheRetired
  );
  second.free();
  const codeOfTheFreed = await errorCodeOf(() => second.getMemoryStatistics());
  const third = await runtime.initWasm();
  const localSides = startMatchOnScenario(third, archive);
  report.check(
    "after free() a fresh instance works",
    codeOfTheFreed === "INSTANCE_FREED" && third.generation === 3 && localSides.length > 0
  );
  third.free();
}

/** A module of another version than the generated types is rejected. */
async function rejectOtherVersion(bridge, report) {
  const { loader, faults } = createFaultyLoader(bridge.loadRawModule);
  faults.abiVersion = "another version";
  const code = await errorCodeOf(() => bridge.createBridgeRuntime(loader).initWasm());
  report.check("a module of another version is rejected", code === "ABI_MISMATCH", code);
}

/** The module loads from the address given, and an address that gives no module fails cleanly. */
async function loadFromAddresses(bridge, addresses, report) {
  const runtime = bridge.createBridgeRuntime(bridge.loadRawModule);
  const instance = await runtime.initWasm({ wasmLocation: addresses.movedCopy });
  report.check("the module loads from a moved copy through wasmLocation", instance.abiVersion().length === 64);
  instance.free();
  const code = await errorCodeOf(() =>
    bridge.createBridgeRuntime(bridge.loadRawModule).initWasm({ wasmLocation: addresses.noModule })
  );
  report.check("an address without a module fails with MODULE_LOAD_FAILED", code === "MODULE_LOAD_FAILED", code);
}

/**
 * Runs the checks of the wrapper.
 *
 * @param {{ createBridgeRuntime: Function, loadRawModule: Function }} bridge - The two internal
 *   parts of the package that make a runtime over a loader.
 * @param {Uint8Array} archive - The `.openhex` archive of the scenario.
 * @param {{ movedCopy: string | URL, noModule: string | URL }} addresses - The address of a second
 *   copy of the `.wasm` file, and an address that gives no module.
 * @param report - The report that gets the checks.
 */
export async function checkWrapper(bridge, archive, addresses, report) {
  report.section("The wrapper");
  await restoreAfterException(bridge, archive, report);
  await replaceAndFree(bridge, archive, report);
  await rejectOtherVersion(bridge, report);
  await loadFromAddresses(bridge, addresses, report);
}
