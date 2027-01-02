/** A static file server for the browser trial that listens on 127.0.0.1 only. */

import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { extname, join, normalize, sep } from "node:path";

/** Content types of the files the trial serves; `.wasm` must be exact for streaming compilation. */
const CONTENT_TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".mjs": "text/javascript; charset=utf-8",
  ".wasm": "application/wasm"
};

/** Returns the file below `rootDirectory` that a request path names, or `null` for a path outside. */
function fileOfRequest(rootDirectory, requestUrl) {
  const requestPath = decodeURIComponent(new URL(requestUrl, "http://127.0.0.1").pathname);
  const filePath = normalize(join(rootDirectory, requestPath));
  return filePath.startsWith(rootDirectory + sep) ? filePath : null;
}

/** Answers one request with the file it names, or with 404. */
async function answer(rootDirectory, request, response) {
  const filePath = fileOfRequest(rootDirectory, request.url);
  try {
    const body = await readFile(filePath ?? "");
    const contentType = CONTENT_TYPES[extname(filePath)] ?? "application/octet-stream";
    response.writeHead(200, { "content-type": contentType, "cache-control": "no-store" });
    response.end(body);
  } catch {
    response.writeHead(404, { "content-type": "text/plain" });
    response.end("not found");
  }
}

/**
 * Serves the files below `rootDirectory` on a free port of 127.0.0.1.
 *
 * @param {string} rootDirectory - The absolute directory to serve.
 * @returns {Promise<{ port: number, close: () => void }>} The port, and a function that stops
 *   the server.
 */
export function serveDirectory(rootDirectory) {
  const server = createServer((request, response) => answer(rootDirectory, request, response));
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      resolve({ port: server.address().port, close: () => server.close() });
    });
  });
}
