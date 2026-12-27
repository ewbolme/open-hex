# Readable code and tests

These rules apply to every file in this repository, production code and tests
alike. They come on top of the language's standard style guide and the
formatter this repository uses.

## Names

- A name says what the value holds or what the function does, in this
  project's vocabulary.
- No placeholder names such as `data`, `res`, `tmp`, `val`, `obj` or `info`.
- No dropped vowels and no abbreviations (`cfg`, `msg`, `fm`, `dt`, `txn`),
  unless the design or an external interface uses that exact term.
- Single letters only as loop indexes.

## Doc comments

- Every module, class and function has a doc comment in the language's
  convention.
- For a public class or function, the doc comment says what it does and what a
  caller must know: inputs, result, and errors raised.
- For a private helper, one line that says what it does is enough.
- A doc comment that only repeats the name is not enough. Comments explain
  why; they never restate the code.

## Tests

- A test's name states the behavior and the expected outcome.
- Every test file has a module doc comment that says what it covers.
- Test classes, test methods, helpers and fixtures each get a one-line doc
  comment that says what they set up or check.
- Test data and local variables follow the naming rules above.
- One behavior per test. Split a test that checks several.
- Cover four or more similar cases with one table-driven test, not with
  copied test methods.
- Keep test helpers small: plain data and direct helpers before builder
  classes, and a shared helper module only when several test files need it.
- When the work follows a design document, a test class's doc comment names
  the goal or invariant it covers.

## Layout

- One job per file. When a file starts doing a second job, split it.
- Code used by more than one module lives in a shared module. Never copy a
  helper.
- Do not repeat a block of logic. Factor it into one function.
- Keep command-line entry points thin: parse arguments, call the library
  code, print the result.
- Keep functions short enough to read on one screen, and split the ones that
  are not.
