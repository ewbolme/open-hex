/**
 * A loader whose raw modules can be made to fail in the two ways a trial must show: an exception
 * out of the module in the middle of a match, and a module of another version.
 */

/** Answers `abi_version` in the module's place, in the shape of a raw outcome. */
function versionOutcome(abiVersion) {
  return { error_json: undefined, text: abiVersion, bytes: undefined, free() {} };
}

/** Returns one member of the raw module; a function member first applies the faults set. */
function memberWithFaults(rawModule, memberName, faults) {
  const member = rawModule[memberName];
  if (typeof member !== "function") {
    return member;
  }
  return (...rawArguments) => {
    if (faults.throwingCall === memberName) {
      faults.throwingCall = null;
      throw new Error("simulated exception of the trial");
    }
    if (memberName === "abi_version" && faults.abiVersion !== null) {
      return versionOutcome(faults.abiVersion);
    }
    return member.apply(rawModule, rawArguments);
  };
}

/**
 * Wraps a loader of the package.
 *
 * @param {Function} loadRawModule - `loadWebRawModule` or `loadNodeRawModule`.
 * @returns `loader`, to give to `createBridgeRuntime`, and `faults`: set `throwingCall` to the
 *   name of a raw method to make its next call throw once, and `abiVersion` to a text to make
 *   every module report that version.
 */
export function createFaultyLoader(loadRawModule) {
  const faults = { throwingCall: null, abiVersion: null };
  const loader = async (wasmLocation) => {
    const rawModule = await loadRawModule(wasmLocation);
    return new Proxy(rawModule, {
      get: (target, memberName) => memberWithFaults(target, memberName, faults)
    });
  };
  return { loader, faults };
}
