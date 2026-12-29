/**
 * TypeScript Compiler API AST-based browser-hygiene and split-package boundary
 * linter for `@open-hex/llm-orchestrator` (`design.md` §2.2.1, §4.3.1, `REV-075`).
 *
 * Exports `scanSourceForForbiddenUsage` and `lintPackage` without import-time side effects.
 */

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import ts from "typescript";

const SCRIPT_FILE_PATH = fileURLToPath(import.meta.url);
const SCRIPT_DIRECTORY = path.dirname(SCRIPT_FILE_PATH);
const DEFAULT_PACKAGE_ROOT = path.resolve(SCRIPT_DIRECTORY, "..");

/** Case-insensitive extensions scanned across `src/browser/` and `dist/browser/`. */
const SCANNED_FILE_EXTENSIONS = new Set([".ts", ".mts", ".cts", ".js", ".mjs", ".cjs"]);

/** Compiled JavaScript extensions required to exist under `dist/browser/`. */
const COMPILED_JS_EXTENSIONS = new Set([".js", ".mjs", ".cjs"]);

/** Node-host and dynamic-code-execution identifiers forbidden in browser entrypoint modules. */
const FORBIDDEN_BROWSER_IDENTIFIERS = new Set([
  "eval",
  "Function",
  "AsyncFunction",
  "GeneratorFunction",
  "process",
  "getBuiltinModule",
  "require",
  "Buffer",
  "global",
  "__dirname",
  "__filename",
  "module",
  "exports"
]);

/** Global host roots restricted to direct non-computed static property accesses. */
const GLOBAL_ROOT_IDENTIFIERS = new Set(["globalThis", "window", "self", "global"]);

/** Timer functions whose string-typed first argument performs implicit dynamic evaluation. */
const STRING_EVAL_TIMERS = new Set(["setTimeout", "setInterval"]);

/** Property keys forbidden in destructuring bindings, assignments, or reflection lookups. */
const FORBIDDEN_REFLECTION_OR_DESTRUCTURED_KEYS = new Set(["constructor", "getBuiltinModule"]);

/** Exact workspace runtime packages permitted as static imports from browser modules. */
const ALLOWED_STATIC_BARE_PACKAGES = new Set([
  "@open-hex/protocol-types",
  "@open-hex/agent-prompts-and-memory"
]);

/** Exact optional peer package permitted in literal dynamic `import(...)` inside browser modules. */
const ALLOWED_DYNAMIC_IMPORT_SPECIFIER = "@open-hex/wasm-bridge";

/** Maximum recursion depth when statically folding string keys. */
const MAX_STATIC_KEY_DEPTH = 64;

/** Maximum recursion depth when inspecting destructuring assignment targets. */
const MAX_ASSIGNMENT_PATTERN_DEPTH = 64;

// Standalone pre-build copy of shared_helpers utilities so lint.mjs can run before `tsc` compiles dist/.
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

/** Reports whether `candidate` is a non-null plain object (excluding arrays). */
function isPlainObject(candidate) {
  if (typeof candidate !== "object" || candidate === null || Array.isArray(candidate)) {
    return false;
  }
  const prototype = Object.getPrototypeOf(candidate);
  return prototype === Object.prototype || prototype === null;
}

/** Verifies a relative POSIX module specifier stays strictly inside `src/browser` or `dist/browser`. */
function isAllowedRelativeBrowserSpecifier(specifier, relativePath) {
  if (specifier.includes("//")) {
    return false;
  }
  const normalizedFilePath = path.posix
    .normalize(relativePath.replaceAll("\\", "/"))
    .replace(/^\/+/, "");
  const rootPrefix = normalizedFilePath.startsWith("src/browser/")
    ? "src/browser"
    : normalizedFilePath.startsWith("dist/browser/")
      ? "dist/browser"
      : null;
  const minimumDepth = rootPrefix !== null ? 2 : 0;
  const fileDirectory = path.posix.dirname(normalizedFilePath);
  const startSegments = fileDirectory === "." ? [] : fileDirectory.split("/");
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

/** Reports whether a static module specifier matches Cut 7's browser allowlist without escapes. */
function isAllowedBrowserModuleSpecifier(specifier, relativePath) {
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
  if (specifier.startsWith("node:")) {
    return false;
  }
  if (ALLOWED_STATIC_BARE_PACKAGES.has(specifier)) {
    return true;
  }
  for (const allowedPackage of ALLOWED_STATIC_BARE_PACKAGES) {
    const prefix = `${allowedPackage}/`;
    if (specifier.startsWith(prefix)) {
      const subpath = specifier.slice(prefix.length);
      const segments = subpath.split("/");
      return (
        subpath.length > 0 &&
        segments.every((segment) => segment.length > 0 && segment !== "." && segment !== "..")
      );
    }
  }
  if (specifier.startsWith("./") || specifier.startsWith("../")) {
    return isAllowedRelativeBrowserSpecifier(specifier, relativePath);
  }
  return false;
}

/** Selects the TypeScript parser `ScriptKind` from a file path's extension. */
function resolveScriptKind(filePath) {
  const extension = path.extname(filePath).toLowerCase();
  if (extension === ".js" || extension === ".mjs" || extension === ".cjs") {
    return ts.ScriptKind.JS;
  }
  return ts.ScriptKind.TS;
}

/** Unwraps parentheses and TypeScript assertion/non-null wrappers around an expression. */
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

/** Extracts a static string key by folding string literals, `+` concatenations, and templates. */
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

/** Reports whether an expression targets a global host root (`globalThis`, `window`, `self`, `global`). */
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
    return (
      key !== null &&
      GLOBAL_ROOT_IDENTIFIERS.has(key) &&
      isGlobalRootExpression(unwrapped.expression)
    );
  }
  return false;
}

/** Reports whether a global root identifier appears strictly as a direct non-computed static property base. */
function isDirectStaticPropertyAccessOnGlobalRoot(identifierNode) {
  const parent = identifierNode.parent;
  if (!parent || !ts.isPropertyAccessExpression(parent) || parent.expression !== identifierNode) {
    return false;
  }
  return !GLOBAL_ROOT_IDENTIFIERS.has(parent.name.text);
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
    return isStringLikeExpression(unwrapped.left) || isStringLikeExpression(unwrapped.right);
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

/** Reports whether `callee` targets `Reflect.get` or `Object.getOwnPropertyDescriptor`. */
function isForbiddenReflectionCallee(callee) {
  let receiverExpression = null;
  let methodName = null;
  if (ts.isPropertyAccessExpression(callee)) {
    receiverExpression = unwrapExpression(callee.expression);
    methodName = callee.name.text;
  } else if (ts.isElementAccessExpression(callee)) {
    receiverExpression = unwrapExpression(callee.expression);
    methodName = extractStaticStringKey(callee.argumentExpression);
  }
  if (receiverExpression === null || methodName === null) {
    return false;
  }
  const rootName = ts.isIdentifier(receiverExpression)
    ? receiverExpression.text
    : ts.isPropertyAccessExpression(receiverExpression) &&
        isGlobalRootExpression(receiverExpression.expression)
      ? receiverExpression.name.text
      : null;
  return (
    (rootName === "Reflect" && methodName === "get") ||
    (rootName === "Object" && methodName === "getOwnPropertyDescriptor")
  );
}

/** Inspects `Reflect.get` and `Object.getOwnPropertyDescriptor` calls for forbidden keys. */
function inspectReflectionCall(node, callee, relativePath, violations) {
  if (!ts.isCallExpression(node) || !isForbiddenReflectionCallee(callee)) {
    return;
  }
  const keyArgument = node.arguments[1];
  const staticKey = keyArgument ? extractStaticStringKey(keyArgument) : null;
  if (
    staticKey !== null &&
    (FORBIDDEN_REFLECTION_OR_DESTRUCTURED_KEYS.has(staticKey) ||
      FORBIDDEN_BROWSER_IDENTIFIERS.has(staticKey))
  ) {
    violations.push(
      `${relativePath}: forbidden reflective property lookup "${staticKey}" detected`
    );
    return;
  }
  const targetArgument = node.arguments[0];
  if (staticKey === null && targetArgument && isGlobalRootExpression(targetArgument)) {
    violations.push(`${relativePath}: forbidden dynamic reflective lookup on global root detected`);
  }
}

/** Inspects call and `new` expressions for dynamic `import()`, `.constructor()`, reflection, and string timers. */
function inspectCallOrNewExpression(node, relativePath, violations) {
  const callee = unwrapExpression(node.expression);

  if (ts.isCallExpression(node) && callee.kind === ts.SyntaxKind.ImportKeyword) {
    const firstArgument = node.arguments[0];
    const staticSpecifier = firstArgument ? extractStaticStringKey(firstArgument) : null;
    if (staticSpecifier !== ALLOWED_DYNAMIC_IMPORT_SPECIFIER) {
      violations.push(
        `${relativePath}: forbidden dynamic import(${staticSpecifier ?? "<dynamic>"}) detected`
      );
    }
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

  inspectReflectionCall(node, callee, relativePath, violations);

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

/** Recursively inspects nested object binding patterns destructured from a global host root. */
function inspectNestedObjectBindingPattern(bindingPattern, relativePath, violations) {
  for (const element of bindingPattern.elements) {
    const propertyKey = extractBindingPropertyKey(element.propertyName, element.name);
    if (propertyKey !== null && FORBIDDEN_BROWSER_IDENTIFIERS.has(propertyKey)) {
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
      if (propertyKey !== null && FORBIDDEN_BROWSER_IDENTIFIERS.has(propertyKey)) {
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
      if (FORBIDDEN_BROWSER_IDENTIFIERS.has(propertyKey)) {
        violations.push(
          `${relativePath}: forbidden global assignment destructuring of "${propertyKey}" detected`
        );
      }
    }
  }
}

/** Recursively inspects destructuring assignment targets for `constructor` / `getBuiltinModule`. */
function inspectAssignmentTargetPattern(expression, relativePath, violations, depth = 0) {
  if (!expression || depth > MAX_ASSIGNMENT_PATTERN_DEPTH) {
    return;
  }
  const target = unwrapExpression(expression);
  if (ts.isObjectLiteralExpression(target)) {
    for (const property of target.properties) {
      if (ts.isPropertyAssignment(property) || ts.isShorthandPropertyAssignment(property)) {
        const propertyKey = extractBindingPropertyKey(property.name, null);
        if (propertyKey !== null && FORBIDDEN_REFLECTION_OR_DESTRUCTURED_KEYS.has(propertyKey)) {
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

/** Inspects destructuring declarations, parameter defaults, and assignments from a global root. */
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

/** Inspects import, export, CommonJS import-require, and type-import nodes against the browser allowlist. */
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
    if (!isAllowedBrowserModuleSpecifier(specifier, relativePath)) {
      violations.push(`${relativePath}: disallowed browser module specifier "${specifier}"`);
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
    if (!isAllowedBrowserModuleSpecifier(specifier, relativePath)) {
      violations.push(`${relativePath}: disallowed browser type import specifier "${specifier}"`);
    }
  }
}

/** Inspects property and element accesses for `.constructor`, `getBuiltinModule`, and global lookups. */
function inspectPropertyOrElementAccess(node, relativePath, violations) {
  if (ts.isPropertyAccessExpression(node)) {
    const propertyName = node.name.text;
    if (propertyName === "constructor") {
      violations.push(`${relativePath}: forbidden .constructor access detected`);
    } else if (propertyName === "getBuiltinModule") {
      violations.push(`${relativePath}: forbidden getBuiltinModule access detected`);
    } else if (
      FORBIDDEN_BROWSER_IDENTIFIERS.has(propertyName) &&
      isGlobalRootExpression(node.expression)
    ) {
      violations.push(
        `${relativePath}: forbidden global property access "${propertyName}" detected`
      );
    }
    return;
  }
  const bracketKey = extractStaticStringKey(node.argumentExpression);
  if (bracketKey === "constructor") {
    violations.push(`${relativePath}: forbidden ["constructor"] bracket access detected`);
  } else if (bracketKey === "getBuiltinModule") {
    violations.push(`${relativePath}: forbidden getBuiltinModule bracket access detected`);
  } else if (isGlobalRootExpression(node.expression)) {
    if (bracketKey === null || FORBIDDEN_BROWSER_IDENTIFIERS.has(bracketKey)) {
      violations.push(
        bracketKey !== null
          ? `${relativePath}: forbidden global bracket access "${bracketKey}" detected`
          : `${relativePath}: forbidden computed global bracket access detected`
      );
    }
  }
}

/** Inspects triple-slash `typeReferenceDirectives` and `referencedFiles` on parsed TypeScript files. */
function inspectTripleSlashDirectives(sourceFile, relativePath, violations) {
  for (const typeDirective of sourceFile.typeReferenceDirectives ?? []) {
    violations.push(
      `${relativePath}: forbidden triple-slash type reference "${typeDirective.fileName}" detected`
    );
  }
  for (const fileReference of sourceFile.referencedFiles ?? []) {
    if (!isAllowedBrowserModuleSpecifier(fileReference.fileName, relativePath)) {
      violations.push(
        `${relativePath}: disallowed triple-slash file reference "${fileReference.fileName}" detected`
      );
    }
  }
}

/** Inspects one TypeScript AST node for browser-hygiene and import-boundary violations. */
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
    if (bindingKey !== null && FORBIDDEN_REFLECTION_OR_DESTRUCTURED_KEYS.has(bindingKey)) {
      violations.push(`${relativePath}: forbidden ${bindingKey} destructuring detected`);
    }
  } else if (ts.isIdentifier(node) && !isNonReferenceIdentifierPosition(node)) {
    if (FORBIDDEN_BROWSER_IDENTIFIERS.has(node.text)) {
      violations.push(
        `${relativePath}: forbidden Node or dynamic-eval identifier "${node.text}" detected`
      );
    } else if (
      GLOBAL_ROOT_IDENTIFIERS.has(node.text) &&
      !isDirectStaticPropertyAccessOnGlobalRoot(node)
    ) {
      violations.push(
        `${relativePath}: forbidden standalone, aliased, or computed global root reference "${node.text}" detected`
      );
    }
  }

  ts.forEachChild(node, (childNode) => inspectAstNode(childNode, relativePath, violations));
}

/**
 * Parses `sourceCode` using TypeScript's real AST compiler and returns all browser-hygiene,
 * Node-API, dynamic-execution, reflection, and import-allowlist violations found.
 *
 * Allows standard browser Web APIs (`fetch`, `globalThis.fetch`, `AbortController`, `URL`,
 * `Headers`, `TextEncoder`, `setTimeout`, `WebAssembly`), approved workspace imports, and
 * literal dynamic `import("@open-hex/wasm-bridge")`.
 *
 * @param {string} sourceCode - Raw TypeScript or JavaScript source text.
 * @param {string} [relativePath="src/browser/sample.ts"] - Relative file path for attribution.
 * @returns {string[]} Array of human-readable violation strings (empty when clean).
 */
export function scanSourceForForbiddenUsage(
  sourceCode,
  relativePath = "src/browser/sample.ts"
) {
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

/** Validates split browser/node `exports` and the `open-hex-cli` `bin` mapping in `package.json`. */
function validateExportsAndBin(manifest, violations) {
  const exportsField = manifest.exports;
  if (!isPlainObject(exportsField)) {
    violations.push("package.json exports must be a plain object");
  } else {
    const rootExport = exportsField["."];
    if (
      !isPlainObject(rootExport) ||
      rootExport.types !== "./dist/browser/index.d.ts" ||
      rootExport.import !== "./dist/browser/index.js"
    ) {
      violations.push(
        'package.json exports["."] must map to ./dist/browser/index.d.ts and ./dist/browser/index.js'
      );
    }
    const nodeExport = exportsField["./node"];
    if (
      !isPlainObject(nodeExport) ||
      nodeExport.types !== "./dist/node/index.d.ts" ||
      nodeExport.import !== "./dist/node/index.js"
    ) {
      violations.push(
        'package.json exports["./node"] must map to ./dist/node/index.d.ts and ./dist/node/index.js'
      );
    }
    const extraExportKeys = Object.keys(exportsField).filter(
      (key) => key !== "." && key !== "./node"
    );
    if (extraExportKeys.length > 0) {
      violations.push(`package.json declares unexpected export keys: ${extraExportKeys.join(", ")}`);
    }
  }

  const binField = manifest.bin;
  if (!isPlainObject(binField) || binField["open-hex-cli"] !== "./dist/node/cli.js") {
    violations.push('package.json bin must declare "open-hex-cli": "./dist/node/cli.js"');
  }
}

/** Validates that `package.json` declares strictly the two approved workspace runtime dependencies. */
function validateRuntimeDependencies(manifest, violations) {
  const dependencies = manifest.dependencies;
  if (!isPlainObject(dependencies)) {
    violations.push("package.json dependencies must be a plain object");
    return;
  }
  const expectedDependencies = {
    "@open-hex/protocol-types": "workspace:*",
    "@open-hex/agent-prompts-and-memory": "workspace:*"
  };
  const dependencyKeys = Object.keys(dependencies).sort(compareCodePoints);
  const expectedKeys = Object.keys(expectedDependencies).sort(compareCodePoints);
  const exactMatch =
    dependencyKeys.length === expectedKeys.length &&
    dependencyKeys.every(
      (key, index) =>
        key === expectedKeys[index] && dependencies[key] === expectedDependencies[key]
    );
  if (!exactMatch) {
    violations.push(
      `package.json dependencies must declare strictly ${JSON.stringify(expectedDependencies)}, found ${JSON.stringify(dependencies)}`
    );
  }
}

/** Validates optional `@open-hex/wasm-bridge` peer dependency declaration and metadata. */
function validateOptionalPeer(manifest, violations) {
  const peerDependencies = manifest.peerDependencies;
  const peerMetadata = manifest.peerDependenciesMeta;
  if (
    !isPlainObject(peerDependencies) ||
    typeof peerDependencies["@open-hex/wasm-bridge"] !== "string" ||
    peerDependencies["@open-hex/wasm-bridge"].length === 0
  ) {
    violations.push('package.json peerDependencies must declare "@open-hex/wasm-bridge"');
  }
  if (
    !isPlainObject(peerMetadata) ||
    !isPlainObject(peerMetadata["@open-hex/wasm-bridge"]) ||
    peerMetadata["@open-hex/wasm-bridge"].optional !== true
  ) {
    violations.push(
      'package.json peerDependenciesMeta["@open-hex/wasm-bridge"] must mark { "optional": true }'
    );
  }
}

/** Rejects non-empty `optionalDependencies` and bundled dependency fields in `package.json`. */
function validateForbiddenDependencyFields(manifest, violations) {
  if (Object.hasOwn(manifest, "optionalDependencies") && manifest.optionalDependencies !== undefined) {
    if (
      !isPlainObject(manifest.optionalDependencies) ||
      Object.keys(manifest.optionalDependencies).length > 0
    ) {
      violations.push("package.json must not declare non-empty optionalDependencies");
    }
  }
  for (const bundleField of ["bundledDependencies", "bundleDependencies"]) {
    if (Object.hasOwn(manifest, bundleField) && manifest[bundleField] !== undefined) {
      const bundleValue = manifest[bundleField];
      const isEmpty =
        bundleValue === false || (Array.isArray(bundleValue) && bundleValue.length === 0);
      if (!isEmpty) {
        violations.push(`package.json must not declare non-empty ${bundleField}`);
      }
    }
  }
}

/** Validates Cut 7's `package.json` split-build exports, `bin`, zero-3P dependencies, and optional peer. */
function validatePackageManifest(manifest) {
  const violations = [];
  if (!isPlainObject(manifest)) {
    violations.push("package.json root must be a plain JSON object");
    return violations;
  }
  if (manifest.type !== "module") {
    violations.push('package.json must set "type": "module"');
  }
  validateExportsAndBin(manifest, violations);
  validateRuntimeDependencies(manifest, violations);
  validateOptionalPeer(manifest, violations);
  validateForbiddenDependencyFields(manifest, violations);
  return violations;
}

/** Validates `tsconfig.browser.json` and `tsconfig.node.json` split-build isolation settings. */
function validateTsconfigFiles(packageRoot, violations) {
  const browserConfigPath = path.join(packageRoot, "tsconfig.browser.json");
  const nodeConfigPath = path.join(packageRoot, "tsconfig.node.json");

  for (const [label, configPath] of [
    ["tsconfig.browser.json", browserConfigPath],
    ["tsconfig.node.json", nodeConfigPath]
  ]) {
    let configStat;
    try {
      configStat = fs.lstatSync(configPath);
    } catch {
      violations.push(`${label} is missing`);
      continue;
    }
    if (configStat.isSymbolicLink() || !configStat.isFile()) {
      violations.push(`${label} must be a regular non-symlink file`);
      continue;
    }
    let parsedConfig;
    try {
      parsedConfig = JSON.parse(fs.readFileSync(configPath, "utf8"));
    } catch {
      violations.push(`${label} could not be parsed as valid JSON`);
      continue;
    }
    const compilerOptions = isPlainObject(parsedConfig?.compilerOptions)
      ? parsedConfig.compilerOptions
      : null;
    if (compilerOptions === null) {
      violations.push(`${label} must declare compilerOptions`);
      continue;
    }
    if (label === "tsconfig.browser.json") {
      if (!Array.isArray(compilerOptions.types) || compilerOptions.types.length !== 0) {
        violations.push("tsconfig.browser.json compilerOptions.types must be []");
      }
      const libList = Array.isArray(compilerOptions.lib) ? compilerOptions.lib : [];
      if (!libList.includes("ES2024") || !libList.includes("DOM")) {
        violations.push('tsconfig.browser.json compilerOptions.lib must include "ES2024" and "DOM"');
      }
    } else {
      const typesList = Array.isArray(compilerOptions.types) ? compilerOptions.types : [];
      if (!typesList.includes("node")) {
        violations.push('tsconfig.node.json compilerOptions.types must include "node"');
      }
    }
  }
}

/** Recursively collects scanned code files under `directoryPath`, rejecting symlinks and recording I/O faults. */
function collectBrowserCodeFiles(directoryPath, packageRoot, violations, isRoot = true) {
  const relativeDirectory = (path.relative(packageRoot, directoryPath) || ".").replaceAll("\\", "/");
  let directoryStat;
  try {
    directoryStat = fs.lstatSync(directoryPath);
  } catch {
    if (!isRoot) {
      violations.push(`${relativeDirectory}: failed to inspect directory metadata`);
    }
    return { exists: false, files: [] };
  }

  if (directoryStat.isSymbolicLink()) {
    violations.push(`${relativeDirectory}: symbolic links are forbidden`);
    return { exists: true, files: [] };
  }
  if (!directoryStat.isDirectory()) {
    violations.push(`${relativeDirectory}: expected a directory`);
    return { exists: true, files: [] };
  }

  let entryNames;
  try {
    entryNames = fs.readdirSync(directoryPath).sort(compareCodePoints);
  } catch {
    violations.push(`${relativeDirectory}: failed to read directory entries`);
    return { exists: true, files: [] };
  }

  const collected = [];
  for (const entryName of entryNames) {
    const fullPath = path.join(directoryPath, entryName);
    const relativePath = path.relative(packageRoot, fullPath).replaceAll("\\", "/");
    let entryStat;
    try {
      entryStat = fs.lstatSync(fullPath);
    } catch {
      violations.push(`${relativePath}: failed to inspect file metadata`);
      continue;
    }

    if (entryStat.isSymbolicLink()) {
      violations.push(`${relativePath}: symbolic links are forbidden`);
      continue;
    }
    if (entryStat.isDirectory()) {
      collected.push(...collectBrowserCodeFiles(fullPath, packageRoot, violations, false).files);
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
 * Validates `package.json`, `tsconfig.browser.json`, `tsconfig.node.json`, `src/browser/**`,
 * and `dist/browser/**` under `packageRoot`, failing closed on missing artifacts, symlinks,
 * unreadable files, or browser-hygiene violations.
 *
 * @param {string} [packageRoot] - Package root directory path (defaults to `@open-hex/llm-orchestrator`).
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
      violations.push("package.json must be a regular non-symlink file");
    } else {
      try {
        const parsedManifest = JSON.parse(fs.readFileSync(manifestPath, "utf8"));
        violations.push(...validatePackageManifest(parsedManifest));
      } catch {
        violations.push("package.json could not be parsed as valid JSON");
      }
    }
  }

  validateTsconfigFiles(packageRoot, violations);

  const sourceScan = collectBrowserCodeFiles(
    path.join(packageRoot, "src", "browser"),
    packageRoot,
    violations,
    true
  );
  if (!sourceScan.exists || sourceScan.files.length === 0) {
    violations.push("src/browser/ is missing or contains zero TypeScript source files");
  }

  const distScan = collectBrowserCodeFiles(
    path.join(packageRoot, "dist", "browser"),
    packageRoot,
    violations,
    true
  );
  const compiledJsFiles = distScan.files.filter((filePath) =>
    COMPILED_JS_EXTENSIONS.has(path.extname(filePath).toLowerCase())
  );
  if (!distScan.exists || compiledJsFiles.length === 0) {
    violations.push("dist/browser/ is missing or contains zero compiled JavaScript files");
  }

  for (const filePath of [...sourceScan.files, ...distScan.files]) {
    const relativePath = path.relative(packageRoot, filePath).replaceAll("\\", "/");
    let rawSource;
    try {
      rawSource = fs.readFileSync(filePath, "utf8");
    } catch {
      violations.push(`${relativePath}: failed to read file contents`);
      continue;
    }
    violations.push(...scanSourceForForbiddenUsage(rawSource, relativePath));
  }

  return { ok: violations.length === 0, violations };
}

/** Reports whether this script was executed directly from the command line. */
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
  console.log(
    "Lint passed: verified package.json, tsconfigs, src/browser/, and dist/browser/ with zero browser-hygiene or import-boundary violations."
  );
}

if (isDirectCliInvocation()) {
  main();
}
