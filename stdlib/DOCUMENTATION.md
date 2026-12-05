# Standard-library documentation workflow

This file adds the repository workflow for the standard library's doc comments to the
[Silk doc comment style guide](../reference/documentation-style-guide.md).

## Example evidence

`silk doctest --stdlib` compiles each ordinary `silk` fence exactly as written, with no prelude or
hidden wrapper. Use `silk,ignore` only when an intentionally invalid example would be less clear as
a complete valid program.

A doctest proves compilation. It does not prove runtime behavior. A claim about results, ownership,
lifecycle, failure, or ordering must have a behavioral test.

## Public representation

Document the public surface that the compiler currently exposes. Do not change visibility during a
documentation-only pass; report a likely visibility defect as a separate issue.

## Completion standard

A standard-library documentation change is complete when each changed claim agrees with
implementation and tests, and each required summary is locally owned by its declaration.
