/**
 * The report of one trial run: figures with their limit from the design's goals, and checks that
 * must hold. It runs unchanged in Node, in a page and in a worker.
 */

/**
 * Creates an empty report.
 *
 * @param {string} title - The first line of the report.
 * @returns The report. `lines` holds what to print, `failedChecks` counts the checks that did not
 *   hold, and `figuresOverLimit` counts the figures above their limit.
 */
export function createReport(title) {
  const report = { lines: [title], failedChecks: 0, figuresOverLimit: 0 };

  /** Notes one fact without judging it. */
  report.note = (label, value) => {
    report.lines.push(`  ${label}: ${value}`);
  };

  /** Notes a figure of a goal and whether it is within `limit`. */
  report.figure = (goal, label, value, limit, unit) => {
    const isWithin = value <= limit;
    report.figuresOverLimit += isWithin ? 0 : 1;
    const verdict = isWithin ? "within" : "OVER";
    report.lines.push(`  ${goal} ${label}: ${formatNumber(value)} ${unit} (${verdict} ${limit} ${unit})`);
  };

  /** Notes whether something that must hold did hold. */
  report.check = (label, holds, detail = "") => {
    report.failedChecks += holds ? 0 : 1;
    report.lines.push(`  ${holds ? "ok" : "FAILED"}: ${label}${detail === "" ? "" : ` (${detail})`}`);
  };

  /** Starts a new part of the report. */
  report.section = (heading) => {
    report.lines.push(heading);
  };

  return report;
}

/** Writes a figure with at most one decimal place. */
function formatNumber(value) {
  return Number.isInteger(value) ? String(value) : value.toFixed(1);
}

/**
 * Returns the last line of a report: the verdict that a person or a script reads first.
 *
 * @param report - A report of `createReport`.
 * @returns `PASSED` or `FAILED`, with the counts behind it.
 */
export function verdictLine(report) {
  const verdict = report.failedChecks === 0 && report.figuresOverLimit === 0 ? "PASSED" : "FAILED";
  return `${verdict}: ${report.failedChecks} failed checks, ${report.figuresOverLimit} figures over their limit`;
}
