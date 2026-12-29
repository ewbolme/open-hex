/**
 * TypeScript AST-based static hygiene linter enforcing INV-7 browser safety and
 * dependency isolation across `packages/agent-prompts-and-memory` (`src/`, `dist/`,
 * and `package.json`). Exports pure helpers with zero import-time side effects.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const SCRIPT_FILE_PATH = fileURLToPath(import.meta.url);
const SCRIPT_DIRECTORY = path.dirname(SCRIPT_FILE_PATH);
const DEFAULT_PACKAGE_ROOT = path.resolve(SCRIPT_DIRECTORY, "..");

/** Case-insensitive extensions scanned across `src/` and `dist/` (`.d.ts` has extname `.ts`). */
const SCANNED_FILE_EXTENSIONS = new Set([".ts", ".mts", ".cts", ".js", ".mjs", ".cjs"]);

/** Compiled JavaScript extensions required to exist under `dist/`. */
const COMPILED_JS_EXTENSIONS = new Set([".js", ".mjs", ".cjs"]);

/** Runtime, dynamic-execution, network, and Node-host identifiers forbidden by INV-7. */
const FORBIDDEN_RUNTIME_IDENTIFIERS = new Set([
  "eval",
  "Function",
  "AsyncFunction",
  "GeneratorFunction",
  "fetch",
  "XMLHttpRequest",
  "WebSocket",
  "EventSource",
  "sendBeacon",
  "Worker",
  "SharedWorker",
  "importScripts",
  "process",
  "getBuiltinModule",
  "require"
]);

/** Global host roots whose properties/brackets are checked against forbidden runtime identifiers. */
const GLOBAL_ROOT_IDENTIFIERS = new Set([
  "globalThis",
  "window",
  "self",
  "global",
  "navigator"
]);

/** Timer functions whose string-typed first argument performs implicit dynamic code evaluation. */
const STRING_EVAL_TIMERS = new Set(["setTimeout", "setInterval"]);

/** Compares two strings strictly in UTF-16 code-point order. */
function compareCodePoints(left, right) {
  if (left < right) {
    return -1;
  }
  if (left > right) {
    return 1;
  }
  return 0;
}

/** Reports whether `value` is a non-null plain object (excluding arrays). */
function isPlainObject(value) {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(value);
  return prototype === Object.prototype || prototype === null;
}

/** Reports whether a static module specifier matches the strict INV-7 allowlist. */
function isAllowedModuleSpecifier(specifier) {
  return (
    specifier.startsWith("./") ||
    specifier.startsWith("../") ||
    specifier === "@open-hex/protocol-types" ||
    specifier.startsWith("@open-hex/protocol-types/")
  );
}

/** Selects the TypeScript parser `ScriptKind` from a file path's lowercased extension. */
function resolveScriptKind(filePath) {
  const extension = path.extname(filePath).toLowerCase();
  if (extension === ".js" || extension === ".mjs" || extension === ".cjs") {
    return ts.ScriptKind.JS;
  }
  return ts.ScriptKind.TS;
}

/** Unwraps parentheses and TypeScript assertion/non-null wrappers around an expression node. */
function unwrapExpression(expression) {
  let current = expression;
  while (
    ts.isParenthesizedExpression(current) ||
    ts.isAsExpression(current) ||
    ts.isTypeAssertionExpression(current) ||
    ts.isNonNullExpression(current) ||
    ts.isSatisfiesExpression(current)
  ) {
    current = current.expression;
  }
  return current;
}

/** Extracts a static string key from a string literal or no-substitution template expression. */
function extractStaticStringKey(expression) {
  const unwrapped = unwrapExpression(expression);
  if (ts.isStringLiteral(unwrapped) || ts.isNoSubstitutionTemplateLiteral(unwrapped)) {
    return unwrapped.text;
  }
  return null;
}

/** Reports whether an expression targets a global host root (`globalThis`, `window`, `self`, `global`, `navigator`). */
function isGlobalRootExpression(expression) {
  const unwrapped = unwrapExpression(expression);
  if (ts.isIdentifier(unwrapped)) {
    return GLOBAL_ROOT_IDENTIFIERS.has(unwrapped.text);
  }
  if (ts.isPropertyAccessExpression(unwrapped)) {
    return (
      isGlobalRootExpression(unwrapped.expression) &&
      GLOBAL_ROOT_IDENTIFIERS.has(unwrapped.name.text)
    );
  }
  if (ts.isElementAccessExpression(unwrapped)) {
    const key = extractStaticStringKey(unwrapped.argumentExpression);
    return key !== null && GLOBAL_ROOT_IDENTIFIERS.has(key) && isGlobalRootExpression(unwrapped.expression);
  }
  return false;
}

/** Reports whether an expression is syntactically a string or string-template expression. */
function isStringLikeExpression(expression) {
  const unwrapped = unwrapExpression(expression);
  if (
    ts.isStringLiteral(unwrapped) ||
    ts.isNoSubstitutionTemplateLiteral(unwrapped) ||
    ts.isTemplateExpression(unwrapped)
  ) {
    return true;
  }
  if (
    ts.isBinaryExpression(unwrapped) &&
    unwrapped.operatorToken.kind === ts.SyntaxKind.PlusToken
  ) {
    return (
      isStringLikeExpression(unwrapped.left) ||
      isStringLikeExpression(unwrapped.right)
    );
  }
  return false;
}

/** Reports whether an `Identifier` appears in a non-reference declaration, label, or member-name slot. */
function isNonReferenceIdentifierPosition(node) {
  const parent = node.parent;
  if (!parent) {
    return false;
  }
  if (ts.isPropertyAccessExpression(parent) && parent.name === node) {
    return true;
  }
  if (
    (ts.isPropertyAssignment(parent) ||
      ts.isPropertySignature(parent) ||
      ts.isPropertyDeclaration(parent) ||
      ts.isMethodDeclaration(parent) ||
      ts.isMethodSignature(parent) ||
      ts.isGetAccessorDeclaration(parent) ||
      ts.isSetAccessorDeclaration(parent)) &&
    parent.name === node
  ) {
    return true;
  }
  if (ts.isBindingElement(parent) && parent.propertyName === node) {
    return true;
  }
  if (ts.isImportSpecifier(parent) || ts.isExportSpecifier(parent)) {
    return true;
  }
  if (
    (ts.isLabeledStatement(parent) ||
      ts.isBreakStatement(parent) ||
      ts.isContinueStatement(parent)) &&
    parent.label === node
  ) {
    return true;
  }
  return false;
}

/** Inspects call and `new` expressions for dynamic `import()`, `require()`, `.constructor()`, and string timers. */
function inspectCallOrNewExpression(node, relativePath, violations) {
  const callee = unwrapExpression(node.expression);

  if (ts.isCallExpression(node) && callee.kind === ts.SyntaxKind.ImportKeyword) {
    violations.push(`${relativePath}: forbidden dynamic import() detected`);
    return;
  }

  if (
    (ts.isPropertyAccessExpression(callee) && callee.name.text === "constructor") ||
    (ts.isElementAccessExpression(callee) &&
      extractStaticStringKey(callee.argumentExpression) === "constructor")
  ) {
    violations.push(`${relativePath}: forbidden .constructor() dynamic execution detected`);
    return;
  }

  if (ts.isCallExpression(node) && node.arguments.length > 0) {
    const isTimerCall =
      (ts.isIdentifier(callee) && STRING_EVAL_TIMERS.has(callee.text)) ||
      (ts.isPropertyAccessExpression(callee) &&
        isGlobalRootExpression(callee.expression) &&
        STRING_EVAL_TIMERS.has(callee.name.text)) ||
      (ts.isElementAccessExpression(callee) &&
        isGlobalRootExpression(callee.expression) &&
        STRING_EVAL_TIMERS.has(extractStaticStringKey(callee.argumentExpression) ?? ""));
    if (isTimerCall && isStringLikeExpression(node.arguments[0])) {
      violations.push(`${relativePath}: forbidden string-argument timer evaluation detected`);
    }
  }
}

/** Inspects destructuring declarations from a global root (e.g., `const { eval: run } = globalThis`). */
function inspectGlobalRootDestructuring(node, relativePath, violations) {
  if (!ts.isObjectBindingPattern(node.name) || !node.initializer) {
    return;
  }
  if (!isGlobalRootExpression(node.initializer)) {
    return;
  }
  for (const element of node.name.elements) {
    let propertyKey = null;
    if (element.propertyName) {
      if (ts.isIdentifier(element.propertyName) || ts.isStringLiteral(element.propertyName)) {
        propertyKey = element.propertyName.text;
      } else if (ts.isComputedPropertyName(element.propertyName)) {
        propertyKey = extractStaticStringKey(element.propertyName.expression);
      }
    } else if (ts.isIdentifier(element.name)) {
      propertyKey = element.name.text;
    }
    if (propertyKey !== null && FORBIDDEN_RUNTIME_IDENTIFIERS.has(propertyKey)) {
      violations.push(
        `${relativePath}: forbidden global destructuring of "${propertyKey}" detected`
      );
    }
  }
}

/** Inspects one TypeScript AST node for INV-7 forbidden imports, runtime execution, or network APIs. */
function inspectAstNode(node, relativePath, violations) {
  if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
    if (node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      const specifier = node.moduleSpecifier.text;
      if (!isAllowedModuleSpecifier(specifier)) {
        violations.push(`${relativePath}: disallowed module specifier "${specifier}"`);
      }
    }
  } else if (ts.isExternalModuleReference(node)) {
    violations.push(`${relativePath}: forbidden CommonJS import-require detected`);
  } else if (ts.isImportTypeNode(node)) {
    if (
      ts.isLiteralTypeNode(node.argument) &&
      ts.isStringLiteral(node.argument.literal) &&
      !isAllowedModuleSpecifier(node.argument.literal.text)
    ) {
      violations.push(
        `${relativePath}: disallowed type import specifier "${node.argument.literal.text}"`
      );
    }
  } else if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
    inspectCallOrNewExpression(node, relativePath, violations);
  } else if (ts.isPropertyAccessExpression(node)) {
    const propertyName = node.name.text;
    if (propertyName === "getBuiltinModule") {
      violations.push(`${relativePath}: forbidden getBuiltinModule access detected`);
    } else if (
      FORBIDDEN_RUNTIME_IDENTIFIERS.has(propertyName) &&
      isGlobalRootExpression(node.expression)
    ) {
      violations.push(`${relativePath}: forbidden global property access "${propertyName}" detected`);
    }
  } else if (ts.isElementAccessExpression(node)) {
    const bracketKey = extractStaticStringKey(node.argumentExpression);
    if (bracketKey === "getBuiltinModule") {
      violations.push(`${relativePath}: forbidden getBuiltinModule bracket access detected`);
    } else if (
      bracketKey !== null &&
      FORBIDDEN_RUNTIME_IDENTIFIERS.has(bracketKey) &&
      isGlobalRootExpression(node.expression)
    ) {
      violations.push(`${relativePath}: forbidden global bracket access "${bracketKey}" detected`);
    }
  } else if (ts.isVariableDeclaration(node)) {
    inspectGlobalRootDestructuring(node, relativePath, violations);
  } else if (ts.isIdentifier(node)) {
    if (
      FORBIDDEN_RUNTIME_IDENTIFIERS.has(node.text) &&
      !isNonReferenceIdentifierPosition(node)
    ) {
      violations.push(`${relativePath}: forbidden identifier "${node.text}" detected`);
    }
  }

  ts.forEachChild(node, (childNode) => inspectAstNode(childNode, relativePath, violations));
}

/**
 * Parses `sourceCode` using TypeScript's real AST parser and returns all INV-7 browser-safety,
 * import-allowlist, dynamic-execution, and network-API violations found.
 *
 * @param {string} sourceCode - Raw JavaScript or TypeScript file text.
 * @param {string} [relativePath="src/sample.ts"] - Relative path used for parser mode and violation reporting.
 * @returns {string[]} Array of human-readable violation strings (empty when clean).
 */
export function scanSourceForForbiddenUsage(sourceCode, relativePath = "src/sample.ts") {
  const violations = [];
  const sourceFile = ts.createSourceFile(
    relativePath,
    sourceCode,
    ts.ScriptTarget.Latest,
    true,
    resolveScriptKind(relativePath)
  );
  inspectAstNode(sourceFile, relativePath, violations);
  return violations;
}

/**
 * Verifies a parsed `package.json` manifest declares strictly
 * `{"@open-hex/protocol-types": "workspace:*"}` in `dependencies` and zero entries in
 * `optionalDependencies`, `peerDependencies`, `bundledDependencies`, or `bundleDependencies`.
 *
 * @param {unknown} manifest - Parsed JSON object from `package.json`.
 * @returns {string[]} Array of manifest hygiene violations (empty when compliant).
 */
export function validatePackageManifest(manifest) {
  const violations = [];
  if (!isPlainObject(manifest)) {
    violations.push("package.json root must be a plain JSON object");
    return violations;
  }

  const dependencies = manifest.dependencies;
  if (!isPlainObject(dependencies)) {
    violations.push(
      `package.json dependencies must be a plain object declaring strictly {"@open-hex/protocol-types": "workspace:*"}, found ${JSON.stringify(dependencies)}`
    );
  } else {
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
  }

  for (const mapField of ["optionalDependencies", "peerDependencies"]) {
    if (Object.hasOwn(manifest, mapField) && manifest[mapField] !== undefined) {
      const value = manifest[mapField];
      if (!isPlainObject(value) || Object.keys(value).length > 0) {
        violations.push(`package.json must not declare non-empty ${mapField}`);
      }
    }
  }

  for (const bundleField of ["bundledDependencies", "bundleDependencies"]) {
    if (Object.hasOwn(manifest, bundleField) && manifest[bundleField] !== undefined) {
      const value = manifest[bundleField];
      const isEmptyBundle =
        value === false || (Array.isArray(value) && value.length === 0);
      if (!isEmptyBundle) {
        violations.push(`package.json must not declare non-empty ${bundleField}`);
      }
    }
  }

  return violations;
}

/** Recursively collects scanned code files while rejecting symbolic links via `fs.lstatSync`. */
function collectCodeFiles(directoryPath, packageRoot, violations) {
  let directoryStat;
  try {
    directoryStat = fs.lstatSync(directoryPath);
  } catch {
    return { exists: false, files: [] };
  }

  const relativeDirectory = path.relative(packageRoot, directoryPath) || ".";
  if (directoryStat.isSymbolicLink()) {
    violations.push(`${relativeDirectory}: symbolic links are forbidden`);
    return { exists: true, files: [] };
  }
  if (!directoryStat.isDirectory()) {
    violations.push(`${relativeDirectory}: expected a directory`);
    return { exists: true, files: [] };
  }

  const collected = [];
  const entryNames = fs.readdirSync(directoryPath).sort(compareCodePoints);
  for (const entryName of entryNames) {
    const fullPath = path.join(directoryPath, entryName);
    const relativePath = path.relative(packageRoot, fullPath);
    const entryStat = fs.lstatSync(fullPath);

    if (entryStat.isSymbolicLink()) {
      violations.push(`${relativePath}: symbolic links are forbidden`);
      continue;
    }
    if (entryStat.isDirectory()) {
      collected.push(...collectCodeFiles(fullPath, packageRoot, violations).files);
    } else if (
      entryStat.isFile() &&
      SCANNED_FILE_EXTENSIONS.has(path.extname(entryName).toLowerCase())
    ) {
      collected.push(fullPath);
    }
  }

  return { exists: true, files: collected };
}

/**
 * Executes complete INV-7 static hygiene linting across `packageRoot`'s `package.json`,
 * `src/`, and `dist/` directories, failing closed on missing/empty build artifacts or symlinks.
 *
 * @param {string} [packageRoot] - Package root directory path (defaults to `@open-hex/agent-prompts-and-memory`).
 * @returns {{ ok: boolean, violations: string[] }} Structured lint report.
 */
export function lintPackage(packageRoot = DEFAULT_PACKAGE_ROOT) {
  const violations = [];
  const manifestPath = path.join(packageRoot, "package.json");

  let manifestStat;
  try {
    manifestStat = fs.lstatSync(manifestPath);
  } catch {
    violations.push("package.json is missing");
    manifestStat = null;
  }

  if (manifestStat !== null) {
    if (manifestStat.isSymbolicLink() || !manifestStat.isFile()) {
      violations.push("package.json must be a regular file (symlinks are forbidden)");
    } else {
      try {
        const parsedManifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
        violations.push(...validatePackageManifest(parsedManifest));
      } catch {
        violations.push("package.json could not be parsed as valid JSON");
      }
    }
  }

  const sourceScan = collectCodeFiles(path.join(packageRoot, "src"), packageRoot, violations);
  if (!sourceScan.exists || sourceScan.files.length === 0) {
    violations.push("src/ is missing or contains zero TypeScript source files");
  }

  const distScan = collectCodeFiles(path.join(packageRoot, "dist"), packageRoot, violations);
  const compiledJsFiles = distScan.files.filter((filePath) =>
    COMPILED_JS_EXTENSIONS.has(path.extname(filePath).toLowerCase())
  );
  if (!distScan.exists || compiledJsFiles.length === 0) {
    violations.push("dist/ is missing or contains zero compiled JavaScript files");
  }

  for (const filePath of [...sourceScan.files, ...distScan.files]) {
    const relativePath = path.relative(packageRoot, filePath);
    const rawSource = fs.readFileSync(filePath, "utf8");
    violations.push(...scanSourceForForbiddenUsage(rawSource, relativePath));
  }

  return { ok: violations.length === 0, violations };
}

/** Reports whether this script was invoked directly as the Node CLI entrypoint. */
function isDirectCliInvocation() {
  const entryArgument = process.argv[1];
  if (typeof entryArgument !== "string" || entryArgument.length === 0) {
    return false;
  }
  const resolvedArgument = path.resolve(entryArgument);
  if (process.platform === "win32") {
    return SCRIPT_FILE_PATH.toLowerCase() === resolvedArgument.toLowerCase();
  }
  return SCRIPT_FILE_PATH === resolvedArgument;
}

/** Thin CLI entrypoint executing `lintPackage` and printing results. */
function main() {
  const report = lintPackage(DEFAULT_PACKAGE_ROOT);
  if (!report.ok) {
    for (const violation of report.violations) {
      console.error(`LINT VIOLATION: ${violation}`);
    }
    process.exitCode = 1;
    return;
  }
  console.log("Lint passed: verified package.json, src/, and dist/ with zero INV-7 violations.");
}

if (isDirectCliInvocation()) {
  main();
}
