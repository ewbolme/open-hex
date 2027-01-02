/** The worker of the browser trial: the short story, the wrapper checks and a whole game. */

import { runTrial } from "./trial_run.js";

/** Posts the report so far; the verdict is `null` until the run is over. */
function postLines(lines, verdict = null) {
  self.postMessage({ lines, verdict });
}

let latestLines = [];
const verdict = await runTrial("In a worker", true, (lines) => {
  latestLines = lines;
  postLines(lines);
});
postLines(latestLines, verdict);
