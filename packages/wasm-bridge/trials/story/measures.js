/** Small measuring helpers of the trials: durations, text sizes and memory sizes. */

/** Bytes of one page of WebAssembly linear memory. */
const PAGE_BYTES = 65_536;
/** Bytes of one mebibyte. */
export const MEBIBYTE = 1_048_576;

/**
 * Runs `action` and measures it.
 *
 * @param {() => Result} action - The call to measure.
 * @returns {{ result: Result, milliseconds: number }} What the call returned and how long it took.
 * @template Result
 */
export function measure(action) {
  const started = performance.now();
  const result = action();
  return { result, milliseconds: performance.now() - started };
}

/**
 * Returns the size in bytes of `value` written as compact JSON text in UTF-8, which is the size
 * of the text that crossed the module boundary.
 */
export function jsonBytes(value) {
  return new TextEncoder().encode(JSON.stringify(value)).length;
}

/** Returns the linear memory of an instance in mebibytes. */
export function linearMemoryMebibytes(instance) {
  return (instance.getMemoryStatistics().linear_memory_pages * PAGE_BYTES) / MEBIBYTE;
}

/** Returns the middle value of a list of numbers that is not empty. */
export function median(values) {
  const ascending = [...values].sort((left, right) => left - right);
  return ascending[Math.floor(ascending.length / 2)];
}
