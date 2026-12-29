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

/** Runtime, dynamic-execution, network, timer, global-root, and Node-host identifiers forbidden by INV-7. */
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
  "require",
  "Buffer",
  "globalThis",
  "window",
  "self",
  "global",
  "navigator",
  "setTimeout",
  "setInterval"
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

/** Property keys forbidden in any destructuring binding or assignment target regardless of source expression. */
const FORBIDDEN_DESTRUCTURED_PROPERTY_KEYS = new Set(["constructor", "getBuiltinModule"]);

/** Maximum recursion depth when statically folding concatenated or templated string keys. */
const MAX_STATIC_KEY_DEPTH = 64;

/** Maximum recursion depth when inspecting destructuring assignment target patterns. */
const MAX_ASSIGNMENT_PATTERN_DEPTH = 64;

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

/** Verifies a relative POSIX module specifier stays strictly inside the source file's allowed root directory. */
function isAllowedRelativeSpecifier(specifier, relativePath) {
  if (specifier.includes("//")) {
    return false;
  }
  const normalizedFilePath = path.posix
    .normalize(relativePath.replaceAll("\\", "/"))
    .replace(/^\/+/, "");
  const rootDirectory = normalizedFilePath.startsWith("src/")
    ? "src"
    : normalizedFilePath.startsWith("dist/")
      ? "dist"
      : null;
  const fileDirectory = path.posix.dirname(normalizedFilePath);
  const startSegments = fileDirectory === "." ? [] : fileDirectory.split("/");
  const minimumDepth = rootDirectory !== null ? 1 : 0;
  const currentSegments = [...startSegments];

  for (const segment of specifier.split("/")) {
    if (segment === ".") {
      continue;
    }
    if (segment.length === 0) {
      return false;
    }
    if (segment === "..") {
      if (currentSegments.length <= minimumDepth) {
        return false;
      }
      currentSegments.pop();
    } else {
      currentSegments.push(segment);
    }
  }
  return currentSegments.length > minimumDepth;
}

/** Reports whether a static module specifier matches the strict INV-7 allowlist without traversal, URL encodings, or backslashes. */
function isAllowedModuleSpecifier(specifier, relativePath) {
  if (
    typeof specifier !== "string" ||
    specifier.length === 0 ||
    specifier.includes("\\") ||
    specifier.includes("\0") ||
    specifier.includes("%") ||
    specifier.includes("?") ||
    specifier.includes("#")
  ) {
    return false;
  }
  if (specifier === "@open-hex/protocol-types") {
    return true;
  }
  if (specifier.startsWith("@open-hex/protocol-types/")) {
    const subpath = specifier.slice("@open-hex/protocol-types/".length);
    const segments = subpath.split("/");
    return (
      subpath.length > 0 &&
      segments.every((segment) => segment.length > 0 && segment !== "." && segment !== "..")
    );
  }
  if (specifier.startsWith("./") || specifier.startsWith("../")) {
    return isAllowedRelativeSpecifier(specifier, relativePath);
  }
  return false;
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

/** Extracts a static string key by folding string literals, `+` concatenations, and static template spans. */
function extractStaticStringKey(expression, depth = 0) {
  if (!expression || depth > MAX_STATIC_KEY_DEPTH) {
    return null;
  }
  const unwrapped = unwrapExpression(expression);
  if (ts.isStringLiteral(unwrapped) || ts.isNoSubstitutionTemplateLiteral(unwrapped)) {
    return unwrapped.text;
  }
  if (
    ts.isBinaryExpression(unwrapped) &&
    unwrapped.operatorToken.kind === ts.SyntaxKind.PlusToken
  ) {
    const leftText = extractStaticStringKey(unwrapped.left, depth + 1);
    if (leftText === null) {
      return null;
    }
    const rightText = extractStaticStringKey(unwrapped.right, depth + 1);
    return rightText === null ? null : leftText + rightText;
  }
  if (ts.isTemplateExpression(unwrapped)) {
    let combined = unwrapped.head.text;
    for (const templateSpan of unwrapped.templateSpans) {
      const spanText = extractStaticStringKey(templateSpan.expression, depth + 1);
      if (spanText === null) {
        return null;
      }
      combined += spanText + templateSpan.literal.text;
    }
    return combined;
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

/** Extracts a static property key name from a binding or object-literal property name node. */
function extractBindingPropertyKey(propertyName, fallbackName) {
  if (propertyName) {
    if (ts.isIdentifier(propertyName) || ts.isStringLiteral(propertyName)) {
      return propertyName.text;
    }
    if (ts.isComputedPropertyName(propertyName)) {
      return extractStaticStringKey(propertyName.expression);
    }
    return null;
  }
  return fallbackName && ts.isIdentifier(fallbackName) ? fallbackName.text : null;
}

/** Recursively inspects nested object binding patterns destructured from a global host root. */
function inspectNestedObjectBindingPattern(bindingPattern, relativePath, violations) {
  for (const element of bindingPattern.elements) {
    const propertyKey = extractBindingPropertyKey(element.propertyName, element.name);
    if (propertyKey !== null && FORBIDDEN_RUNTIME_IDENTIFIERS.has(propertyKey)) {
      violations.push(
        `${relativePath}: forbidden global destructuring of "${propertyKey}" detected`
      );
    }
    if (ts.isObjectBindingPattern(element.name)) {
      inspectNestedObjectBindingPattern(element.name, relativePath, violations);
    }
  }
}

/** Recursively inspects object-literal assignment destructuring targets from a global host root. */
function inspectNestedObjectAssignmentPattern(objectLiteral, relativePath, violations) {
  for (const property of objectLiteral.properties) {
    if (ts.isPropertyAssignment(property)) {
      const propertyKey = extractBindingPropertyKey(property.name, null);
      if (propertyKey !== null && FORBIDDEN_RUNTIME_IDENTIFIERS.has(propertyKey)) {
        violations.push(
          `${relativePath}: forbidden global assignment destructuring of "${propertyKey}" detected`
        );
      }
      const targetExpression = unwrapExpression(property.initializer);
      if (ts.isObjectLiteralExpression(targetExpression)) {
        inspectNestedObjectAssignmentPattern(targetExpression, relativePath, violations);
      }
    } else if (ts.isShorthandPropertyAssignment(property)) {
      const propertyKey = property.name.text;
      if (FORBIDDEN_RUNTIME_IDENTIFIERS.has(propertyKey)) {
        violations.push(
          `${relativePath}: forbidden global assignment destructuring of "${propertyKey}" detected`
        );
      }
    }
  }
}

/** Recursively inspects a destructuring assignment target for forbidden `constructor` or `getBuiltinModule` keys. */
function inspectAssignmentTargetPattern(expression, relativePath, violations, depth = 0) {
  if (!expression || depth > MAX_ASSIGNMENT_PATTERN_DEPTH) {
    return;
  }
  const target = unwrapExpression(expression);
  if (ts.isObjectLiteralExpression(target)) {
    for (const property of target.properties) {
      if (ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property)) {
        const propertyKey = extractBindingPropertyKey(property.name, null);
        if (propertyKey !== null && FORBIDDEN_DESTRUCTURED_PROPERTY_KEYS.has(propertyKey)) {
          violations.push(
            `${relativePath}: forbidden ${propertyKey} assignment destructuring detected`
          );
        }
        if (ts.isPropertyAssignment(property)) {
          inspectAssignmentTargetPattern(property.initializer, relativePath, violations, depth + 1);
        }
      } else if (ts.isSpreadAssignment(property)) {
        inspectAssignmentTargetPattern(property.expression, relativePath, violations, depth + 1);
      }
    }
    return;
  }
  if (ts.isArrayLiteralExpression(target)) {
    for (const element of target.elements) {
      if (ts.isSpreadElement(element)) {
        inspectAssignmentTargetPattern(element.expression, relativePath, violations, depth + 1);
      } else if (!ts.isOmittedExpression(element)) {
        inspectAssignmentTargetPattern(element, relativePath, violations, depth + 1);
      }
    }
    return;
  }
  if (
    ts.isBinaryExpression(target) &&
    target.operatorToken.kind === ts.SyntaxKind.EqualsToken
  ) {
    inspectAssignmentTargetPattern(target.left, relativePath, violations, depth + 1);
  }
}

/** Inspects destructuring declarations, parameter defaults, and assignment patterns from a global root. */
function inspectGlobalRootDestructuring(node, relativePath, violations) {
  if (
    (ts.isVariableDeclaration(node) || ts.isParameter(node)) &&
    ts.isObjectBindingPattern(node.name) &&
    node.initializer &&
    isGlobalRootExpression(node.initializer)
  ) {
    inspectNestedObjectBindingPattern(node.name, relativePath, violations);
    return;
  }
  if (
    ts.isBinaryExpression(node) &&
    node.operatorToken.kind === ts.SyntaxKind.EqualsToken &&
    isGlobalRootExpression(node.right)
  ) {
    const target = unwrapExpression(node.left);
    if (ts.isObjectLiteralExpression(target)) {
      inspectNestedObjectAssignmentPattern(target, relativePath, violations);
    }
  }
}

/** Inspects import, export, CommonJS require, and type-import nodes against the strict specifier allowlist. */
function inspectModuleReferenceNode(node, relativePath, violations) {
  if (ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) {
    if (!node.moduleSpecifier) {
      return;
    }
    if (!ts.isStringLiteral(node.moduleSpecifier)) {
      violations.push(`${relativePath}: non-literal module specifier is forbidden`);
      return;
    }
    const specifier = node.moduleSpecifier.text;
    if (!isAllowedModuleSpecifier(specifier, relativePath)) {
      violations.push(`${relativePath}: disallowed module specifier "${specifier}"`);
    }
    return;
  }
  if (ts.isExternalModuleReference(node)) {
    violations.push(`${relativePath}: forbidden CommonJS import-require detected`);
    return;
  }
  if (ts.isImportTypeNode(node)) {
    if (!ts.isLiteralTypeNode(node.argument) || !ts.isStringLiteral(node.argument.literal)) {
      violations.push(`${relativePath}: non-literal type import specifier is forbidden`);
      return;
    }
    const specifier = node.argument.literal.text;
    if (!isAllowedModuleSpecifier(specifier, relativePath)) {
      violations.push(`${relativePath}: disallowed type import specifier "${specifier}"`);
    }
  }
}

/** Inspects property and element accesses for `.constructor`, `getBuiltinModule`, and global-root lookups. */
function inspectPropertyOrElementAccess(node, relativePath, violations) {
  if (ts.isPropertyAccessExpression(node)) {
    const propertyName = node.name.text;
    if (propertyName === "constructor") {
      violations.push(`${relativePath}: forbidden .constructor access detected`);
    } else if (propertyName === "getBuiltinModule") {
      violations.push(`${relativePath}: forbidden getBuiltinModule access detected`);
    } else if (
      FORBIDDEN_RUNTIME_IDENTIFIERS.has(propertyName) &&
      isGlobalRootExpression(node.expression)
    ) {
      violations.push(`${relativePath}: forbidden global property access "${propertyName}" detected`);
    }
    return;
  }
  const bracketKey = extractStaticStringKey(node.argumentExpression);
  if (bracketKey === "constructor") {
    violations.push(`${relativePath}: forbidden ["constructor"] bracket access detected`);
  } else if (bracketKey === "getBuiltinModule") {
    violations.push(`${relativePath}: forbidden getBuiltinModule bracket access detected`);
  } else if (isGlobalRootExpression(node.expression)) {
    violations.push(
      bracketKey !== null
        ? `${relativePath}: forbidden global bracket access "${bracketKey}" detected`
        : `${relativePath}: forbidden computed global bracket access detected`
    );
  }
}

/** Inspects triple-slash `typeReferenceDirectives` and `referencedFiles` on a parsed TypeScript source file. */
function inspectTripleSlashDirectives(sourceFile, relativePath, violations) {
  for (const typeDirective of sourceFile.typeReferenceDirectives ?? []) {
    violations.push(
      `${relativePath}: forbidden triple-slash type reference "${typeDirective.fileName}" detected`
    );
  }
  for (const fileReference of sourceFile.referencedFiles ?? []) {
    if (!isAllowedModuleSpecifier(fileReference.fileName, relativePath)) {
      violations.push(
        `${relativePath}: disallowed triple-slash file reference "${fileReference.fileName}" detected`
      );
    }
  }
}

/** Inspects one TypeScript AST node for INV-7 forbidden imports, runtime execution, or network APIs. */
function inspectAstNode(node, relativePath, violations) {
  if (
    ts.isImportDeclaration(node) ||
    ts.isExportDeclaration(node) ||
    ts.isExternalModuleReference(node) ||
    ts.isImportTypeNode(node)
  ) {
    inspectModuleReferenceNode(node, relativePath, violations);
  } else if (ts.isCallExpression(node) || ts.isNewExpression(node)) {
    inspectCallOrNewExpression(node, relativePath, violations);
  } else if (ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) {
    inspectPropertyOrElementAccess(node, relativePath, violations);
  } else if (ts.isVariableDeclaration(node) || ts.isParameter(node)) {
    inspectGlobalRootDestructuring(node, relativePath, violations);
  } else if (ts.isBinaryExpression(node)) {
    inspectGlobalRootDestructuring(node, relativePath, violations);
    if (node.operatorToken.kind === ts.SyntaxKind.EqualsToken) {
      inspectAssignmentTargetPattern(node.left, relativePath, violations);
    }
  } else if (ts.isForOfStatement(node) || ts.isForInStatement(node)) {
    if (!ts.isVariableDeclarationList(node.initializer)) {
      inspectAssignmentTargetPattern(node.initializer, relativePath, violations);
    }
  } else if (ts.isBindingElement(node)) {
    const bindingKey = extractBindingPropertyKey(node.propertyName, node.name);
    if (bindingKey !== null && FORBIDDEN_DESTRUCTURED_PROPERTY_KEYS.has(bindingKey)) {
      violations.push(`${relativePath}: forbidden ${bindingKey} destructuring detected`);
    }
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
 * import-allowlist, dynamic-execution, triple-slash reference, and network-API violations found.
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
  inspectTripleSlashDirectives(sourceFile, relativePath, violations);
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
