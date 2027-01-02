/** The page of the browser trial: runs the short trial itself and the long one in a worker. */

import { runTrial } from "./trial_run.js";

/** Verdicts of the two runs; `null` while a run is going. */
const verdicts = { page: null, worker: null };
/** Errors that reached the page outside a run. */
const pageErrors = [];

/** Writes lines into one of the two report boxes. */
function showLines(elementId, lines) {
  document.getElementById(elementId).textContent = lines.join("\n");
}

/** Tells the verdict of the whole trial: failed on any failed run or page error. */
function overallVerdict(isDone) {
  const runs = [verdicts.page, verdicts.worker];
  const hasFailed = pageErrors.length > 0 || runs.some((verdict) => verdict?.startsWith("FAILED"));
  if (hasFailed) {
    return "FAILED";
  }
  return isDone ? "PASSED" : "running";
}

/** Shows the state of both runs in the page and in its title, where a script can read it. */
function showVerdict() {
  const isDone = verdicts.page !== null && verdicts.worker !== null;
  const parts = [
    `trial ${overallVerdict(isDone)}`,
    `page ${verdicts.page ?? "running"}`,
    `worker ${verdicts.worker ?? "running"}`
  ];
  const errors = pageErrors.length === 0 ? [] : [`page errors: ${pageErrors.join(" | ")}`];
  document.getElementById("verdict").textContent = [...parts, ...errors].join("; ");
  document.title = `wasm-bridge trial: ${isDone ? "done" : "running"}`;
}

/** Notes an error that no run caught. */
function notePageError(description) {
  pageErrors.push(description);
  showVerdict();
}

/** Starts the worker and shows what it posts. */
function startWorker() {
  const worker = new Worker(new URL("./trial_worker.js", import.meta.url), { type: "module" });
  worker.addEventListener("message", ({ data }) => {
    showLines("worker-report", data.lines);
    verdicts.worker = data.verdict;
    showVerdict();
  });
  worker.addEventListener("error", (event) => {
    // A worker that stopped posts no verdict, so the page gives it one and the trial can end.
    verdicts.worker = "FAILED: the worker stopped with an error";
    notePageError(event.message ? `worker: ${event.message}` : "worker: an error without a message");
  });
}

window.addEventListener("error", (event) => notePageError(event.message));
window.addEventListener("unhandledrejection", (event) => notePageError(String(event.reason)));
startWorker();
verdicts.page = await runTrial("In the page", false, (lines) => showLines("page-report", lines));
showVerdict();
