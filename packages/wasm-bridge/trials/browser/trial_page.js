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

/** Shows the state of both runs in the page and in its title, where a script can read it. */
function showVerdict() {
  const parts = [`page ${verdicts.page ?? "running"}`, `worker ${verdicts.worker ?? "running"}`];
  const errors = pageErrors.length === 0 ? [] : [`page errors: ${pageErrors.join(" | ")}`];
  const isDone = verdicts.page !== null && verdicts.worker !== null;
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
  worker.addEventListener("error", (event) => notePageError(`worker: ${event.message}`));
}

window.addEventListener("error", (event) => notePageError(event.message));
window.addEventListener("unhandledrejection", (event) => notePageError(String(event.reason)));
startWorker();
verdicts.page = await runTrial("In the page", false, (lines) => showLines("page-report", lines));
showVerdict();
