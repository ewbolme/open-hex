/**
 * Static hygiene linter enforcing INV-7 browser safety and dependency isolation
 * across `packages/agent-prompts-and-memory` (`src/`, `dist/`, and `package.json`).
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT_DIRECTORY = path.dirname(fileURLToPath(import.meta.url));
const PACKAGE_ROOT = path.resolve(SCRIPT_DIRECTORY, "..");

const SOURCE_EXTENSIONS = new Set([".ts", ".mts", ".js", ".mjs", ".cjs"]);

/**
 * Strips JavaScript/TypeScript line and block comments while preserving line count
 * and string literals so hygiene regex checks ignore prose in doc comments.
 */
function stripComments(sourceText) {
  let output = "";
  let index = 0;
  let stringQuote = null;

  while (index < sourceText.length) {
    const current = sourceText[index];
    const next = sourceText[index + 1];

    if (stringQuote !== null) {
      output += current;
      if (current === "\\" && index + 1 < sourceText.length) {
        output += next;
        index += 2;
        continue;
      }
      if (current === stringQuote) {
        stringQuote = null;
      }
      index += 1;
      continue;
    }

    if (current === "\"" || current === "'" || current === "`") {
      stringQuote = current;
      output += current;
      index += 1;
      continue;
    }

    if (current === "/" && next === "/") {
      while (index < sourceText.length && sourceText[index] !== "\n") {
        index += 1;
      }
      continue;
    }

    if (current === "/" && next === "*") {
      index += 2;
      while (index < sourceText.length) {
        if (sourceText[index] === "*" && sourceText[index + 1] === "/") {
          index += 2;
          break;
        }
        if (sourceText[index] === "\n") {
          output += "\n";
        }
        index += 1;
      }
      continue;
    }

    output += current;
    index += 1;
  }

  return output;
}

/**
 * Strips string literal contents after checking imports so identifier checks
 * do not flag human-readable error strings mentioning `eval` or `fetch`.
 */
function stripStringLiterals(codeText) {
  let output = "";
  let index = 0;
  let stringQuote = null;

  while (index < codeText.length) {
    const current = codeText[index];
    const next = codeText[index + 1];

    if (stringQuote !== null) {
      if (current === "\\" && index + 1 < codeText.length) {
        index += 2;
        continue;
      }
      if (current === stringQuote) {
        stringQuote = null;
        output += current;
      } else if (current === "\n") {
        output += "\n";
      }
      index += 1;
      continue;
    }

    if (current === "\"" || current === "'" || current === "`") {
      stringQuote = current;
      output += current;
      index += 1;
      continue;
    }

    output += current;
    index += 1;
  }

  return output;
}

/**
 * Recursively collects source and compiled JavaScript/TypeScript file paths.
 */
function collectCodeFiles(directoryPath) {
  if (!fs.existsSync(directoryPath)) {
    return [];
  }

  const collected = [];
  const entries = fs.readdirSync(directoryPath, { withFileTypes: true });
  for (const entry of entries) {
    const fullPath = path.join(directoryPath, entry.name);
    if (entry.isDirectory()) {
      collected.push(...collectCodeFiles(fullPath));
    } else if (entry.isFile() && SOURCE_EXTENSIONS.has(path.extname(entry.name))) {
      collected.push(fullPath);
    }
  }
  return collected;
}

/**
 * Verifies `package.json` declares strictly `"@open-hex/protocol-types": "workspace:*"`
 * as its sole runtime dependency with zero third-party packages.
 */
function validatePackageManifest(violations) {
  const manifestPath = path.join(PACKAGE_ROOT, "package.json");
  const manifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
  const dependencies = manifest.dependencies ?? {};
  const dependencyKeys = Object.keys(dependencies);

  if (
    dependencyKeys.length !== 1 ||
    dependencyKeys[0] !== "@open-hex/protocol-types" ||
    dependencies["@open-hex/protocol-types"] !== "workspace:*"
  ) {
    violations.push(
      `package.json dependencies must declare strictly {"@open-hex/protocol-types": "workspace:*"}, found ${JSON.stringify(dependencies)}`
    );
  }

  if (manifest.optionalDependencies && Object.keys(manifest.optionalDependencies).length > 0) {
    violations.push("package.json must not declare optionalDependencies");
  }
}

/**
 * Scans a single source or compiled file for forbidden Node built-ins, dynamic
 * code execution (`eval` / `new Function`), and network I/O (`fetch`).
 */
function scanFileForForbiddenUsage(filePath, violations) {
  const relativePath = path.relative(PACKAGE_ROOT, filePath);
  const rawSource = fs.readFileSync(filePath, "utf8");
  const commentFree = stripComments(rawSource);
  const literalFree = stripStringLiterals(commentFree);

  const forbiddenNodeImportPattern =
    /\b(?:from\s+["']node:|import\s*\(\s*["']node:|require\s*\(\s*["']node:)/g;
  if (forbiddenNodeImportPattern.test(commentFree)) {
    violations.push(`${relativePath}: forbidden node:* import detected`);
  }

  const forbiddenRuntimePatterns = [
    { label: "eval", pattern: /\beval\s*\(/ },
    { label: "indirect eval", pattern: /\b(?:globalThis|window|self)\s*\.\s*eval\b/ },
    { label: "new Function", pattern: /\bnew\s+Function\s*\(/ },
    { label: "Function constructor", pattern: /(?:^|[^\w.$])Function\s*\(/ },
    { label: "fetch", pattern: /\bfetch\s*\(/ },
    { label: "globalThis.fetch", pattern: /\b(?:globalThis|window|self)\s*\.\s*fetch\b/ }
  ];

  for (const check of forbiddenRuntimePatterns) {
    if (check.pattern.test(literalFree)) {
      violations.push(`${relativePath}: forbidden ${check.label} usage detected`);
    }
  }
}

/**
 * Executes all static hygiene checks and exits non-zero if any violation is found.
 */
function main() {
  const violations = [];
  validatePackageManifest(violations);

  const sourceDirectory = path.join(PACKAGE_ROOT, "src");
  const distDirectory = path.join(PACKAGE_ROOT, "dist");
  const sourceFiles = collectCodeFiles(sourceDirectory);
  const distFiles = collectCodeFiles(distDirectory);

  if (sourceFiles.length === 0) {
    violations.push("src/ contains zero TypeScript source files");
  }

  for (const filePath of [...sourceFiles, ...distFiles]) {
    scanFileForForbiddenUsage(filePath, violations);
  }

  if (violations.length > 0) {
    for (const violation of violations) {
      console.error(`LINT VIOLATION: ${violation}`);
    }
    process.exitCode = 1;
    return;
  }

  console.log(
    `Lint passed: checked ${sourceFiles.length} src file(s), ${distFiles.length} dist file(s), and package.json.`
  );
}

main();
