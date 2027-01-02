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

/**
 * Returns the file below `rootDirectory` that a request path names.
 *
 * @throws {Error} For a path that cannot be read as an address or that lies outside the directory.
 */
function fileOfRequest(rootDirectory, requestUrl) {
  const requestPath = decodeURIComponent(new URL(requestUrl, "http://127.0.0.1").pathname);
  const filePath = normalize(join(rootDirectory, requestPath));
  if (!filePath.startsWith(rootDirectory + sep)) {
    throw new Error("the request names no file of the served directory");
  }
  return filePath;
}

/** Answers one request with the file it names, or with 404 for any path it cannot serve. */
async function answer(rootDirectory, request, response) {
  try {
    // Inside the `try`: a malformed path must get a 404 and never end the server.
    const filePath = fileOfRequest(rootDirectory, request.url);
    const body = await readFile(filePath);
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
 * @returns {Promise<number>} The port. The server runs until its process is stopped; the promise
 *   rejects with the server's error when it cannot listen.
 */
export function serveDirectory(rootDirectory) {
  const server = createServer((request, response) => answer(rootDirectory, request, response));
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      resolve(server.address().port);
    });
  });
}
