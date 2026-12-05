# Doc comment style guide

Doc comments are the primary documentation for public Silk APIs: a reader must be able to select
and use an API from its comment or generated reference page alone. The standard library and official
examples must follow this guide, and published packages should. It does not change the meaning or
validity of programs.

## Standard structure

Every public API has a doc comment with one short, standalone summary. Add other sections only when
they teach something, in this order:

1. `# When to use`
2. `# Details`
3. `# Errors`, for operations that can fail
4. `# Gotchas`
5. `# Examples`
6. `# See also`, for module comments only

The template is a menu, not a checklist. Omit an empty, repetitive, or speculative section.

Declaration comments put one blank comment line between the summary, each heading, its content, and
each example heading:

````silk,ignore
/// Returns one value that has the documented result.
///
/// # When to use
///
/// Use this function when the reader must select this API.
///
/// # Details
///
/// Explain the mental model, guarantees, options, or observable behavior.
///
/// # Errors
///
/// - `ExampleError.Reason` if one stable condition occurs. State the result for the caller.
///
/// # Gotchas
///
/// Explain a concrete precondition, boundary, failure, or surprise.
///
/// # Examples
///
/// ## Use the result in one complete program
///
/// Explain a choice only when the code cannot show it.
///
/// ```silk
/// import silk.core.option { Option }
///
/// pub fn main() -> i32 {
///   let value = Option<i32>.some(2)
///   let result = move value
///     |> Option<i32>.unwrapOr(0)
///   if result != 2 {
///     return 1
///   }
///   return 0
/// }
/// ```
````

## When to document

Use `//!` for each public module and `///` for each public declaration, field, variant, function,
method, constant, service or interface operation, constructor, and nameable implementation member,
however small. A module or type comment does not replace a member comment. Put each `///` block
directly before its documented item.

## Each item carries its own description

Hover, completion, and signature help show only the item's own comment, never the module comment.
Put each item's purpose, selection rule, behavior, errors, and gotchas in its own `///` comment. The
`//!` comment gives the overview (the shared model, how the items work together, when to select the
module) and may repeat item facts, but is never the only place of one. For example, the
`silk.mem.box` module comment says that dropping a chain of boxes uses one stack frame for each
link, so the `Box` comment must say it too.

## Each comment is self-sufficient

Write each comment for a reader who sees only that comment and its example. Do not point to another
comment instead of stating the facts (the preflight `DocComments` check rejects phrases such as “see
above”), and do not write “like [`other`]” or “the same as [`other`]” as the only statement of a
behavior. A link may add information but must not hold required information: repeat each
precondition, failure mode, ownership rule, and safety rule that controls correct use. Repetition
between related comments is correct.

Weak:

```silk,ignore
/// Like [`park`], but returns after `timeout` nanoseconds without a token.
```

Good:

```silk,ignore
/// Consumes a waiting token, or sleeps until a token arrives or `timeout` nanoseconds pass.
/// Returns `true` if it consumed a token, or `false` if the time passed first.
```

Internal members can use shorter comments. Document the reason for a helper, an invariant, or a
non-obvious constraint. Do not add a teaching comment to a trivial private operation.

## Module header documentation

Every public module starts with a `//!` block, before imports, ordinary comments, and declarations.
The header teaches the shared model: it names the principal type or capability and its principal
operations, and helps the reader select this module over a related one.

Use one summary paragraph, then useful sections in the standard order, with one `##` title for each
example under `# Examples`. Put one blank `//!` line before each section and its content directly
after its heading. The header of `stdlib/silk/mem/box.silk` is the model.

### Module category

End a module header with one `@category` line, after one blank `//!` line:

```silk,ignore
//! # See also
//! Use the `silk.text.char` module when a value is a Unicode scalar rather than an arbitrary byte.
//!
//! @category Numbers
```

The category is a short title-case name, such as `Numbers`, `Collections`, or `HTTP`; reuse an
existing one when it fits (`grep -rh '@category' stdlib/silk | sort | uniq -c` lists them). The
tag counts only on the last header line. `silk doc-reference` shows it in the index's Category
column and on the module page. Give every standard-library module a category.

## Links and related APIs

Use a link when navigation helps the reader understand, select, or use the API. Do not link a name
only because a link is possible.

Use a shortcut symbol link for a documented symbol in the same module:

- ``[`Box`]`` links the principal type.
- ``[`make`]`` links a constructor or operation.
- ``[`get`]``, ``[`getMut`]``, and ``[`into`]`` link related operations.

The link text is the exact public symbol name. Every symbol link must resolve to one target;
`silk doc` only warns on standard error about an unresolved link, so read its output.

Use code formatting without a link when:

- the text refers to the member that owns the current comment;
- the name is a value, expression, parameter, or language construct;
- the symbol-link resolver cannot reach the target; or
- repeated links make a paragraph difficult to read.

For example, use `self`, `None`, `|>`, and `silk.text.string.String` as code when no resolvable symbol
link is available.

Link a related API when it is:

- a safer or more general alternative;
- an inverse operation;
- a constructor for the documented type;
- a principal consumer of the result; or
- necessary to explain a choice between similar operations.

Link only the first useful mention in a paragraph, never with “here” as link text. Link an external
document as `[descriptive title](https://example.com)` to its stable primary source, never as a raw
URL. Use `# See also` only in a module header; in a member comment, put the relationship in the
relevant section.

## Complete comments

A complete comment gives information that the declaration and types cannot give. Depending on the
API, this information includes:

- its purpose and result;
- the reason to select it instead of a related API;
- its mental model and important guarantees;
- observable defaults and option behavior;
- ownership, mutation, laziness, allocation, ordering, or concurrency behavior;
- failure conditions, boundary cases, and non-obvious preconditions; and
- a realistic example when prose and the declaration are not sufficient.

Completeness does not mean that prose repeats the signature. Do not list each parameter, restate an
obvious type, or describe an implementation detail with no observable effect.

Before approval, confirm that a reader can answer these questions:

1. What does this API do?
2. Is this the API that I must select?
3. What behavior does the API guarantee?
4. What can surprise me?
5. Can I adapt the example to my program?

A simple constant can need only a summary. A concurrency primitive can need the complete structure.

## Summary

The summary is required. Editors, completion lists, and generated indexes frequently show only the
summary. It must stand alone.

- Write exactly one short paragraph that states the public contract, not the technique.
- Start a function with a present-tense verb, such as “Returns”, “Creates”, or “Runs”, and
  describe a type or value with a precise noun phrase; never start with “This function”, “This
  method”, or the symbol name.
- Name an important distinction when its omission makes the API sound like a related API.
- Do not promise behavior that the API does not guarantee.

Good:

```silk,ignore
/// Returns the first element that satisfies `predicate`, or `None` if no element matches.
```

Weak:

```silk,ignore
/// Finds an element.
```

The weak summary does not identify the selected element or the absent result.

## When to use

`# When to use` helps the reader select an API. It must add selection guidance and not repeat the
summary.

Add it when:

- related APIs have similar names or overlapping capabilities;
- the API has an important trade-off;
- the API supports a specific composition pattern; or
- ownership, performance, failure, or lifecycle controls the selection.

Start with “Use” and write from the reader's goal.

Good:

```silk,ignore
/// # When to use
///
/// Use this function when you must inspect a sequence without consuming it.
```

Weak:

```silk,ignore
/// # When to use
///
/// Use this function when you want to call `peek`.
```

When two APIs form a choice, explain the niche of each API in its own comment. Do not put the full
module catalog in one member comment.

## Details

`# Details` teaches the mental model and the behavior that a caller can use. It answers “How does
this API behave?” and “What does the API guarantee?”

Useful subjects include:

- evaluation order, laziness, and callback execution;
- ownership, borrowing, copying, mutation, and allocation;
- ordering, deduplication, buffering, batching, and backpressure;
- cancellation, cleanup, concurrency, and thread-safety guarantees;
- the interaction of options or overloads;
- observable defaults;
- stable complexity guarantees that affect API selection; and
- the relationship between inputs, outputs, and errors.

Use a short paragraph for one idea. Use a list for parallel facts. Explain the public concept before
lower-level mechanics. Include an implementation technique only when callers can observe it.

Do not use `# Details` as a collection of unrelated facts. Put selection facts in `# When to use`.
Put hazards and surprises in `# Gotchas`.

## Errors

`# Errors` lists each failure of an operation that has a failure channel (`!`) or that returns a
`Result`. Use one list item for each failure value:

- Start with the failure value as code, such as `BufferError.Terminal`.
- State the stable condition that causes the failure.
- State the observable state after the failure, such as partial progress, a terminal state, or no
  change.

Good:

```silk,ignore
/// # Errors
///
/// - `BufferError.Terminal` if an earlier failure made the buffer terminal.
/// - `BufferError.WriteFailed` if the transport fails or `deadline` passes. The buffer becomes
///   terminal. `accepted` gives the number of `input` bytes that the buffer accepted.
```

Weak:

```silk,ignore
/// # Errors
///
/// Fails on I/O errors.
```

Put a failure in `# Errors` and not in `# Gotchas`. Use `# Gotchas` for a trap that the failure
channel does not show, such as a trap on an out-of-range index.

## Gotchas

`# Gotchas` records concrete facts that can make reasonable code incorrect. It is not a required
warning label.

Add it for:

- a non-obvious precondition;
- a boundary case with a surprising result;
- partial consumption or mutation before failure;
- truncation, overflow, precision loss, or platform dependence;
- a resource lifetime or cleanup hazard;
- a cancellation or concurrency race;
- a trap or error that the type does not make clear; or
- behavior that readers can confuse with a related API.

State the trigger and observable result. State how to prevent the problem when that information is
useful.

Good:

```silk,ignore
/// # Gotchas
///
/// If `limit` is zero, the callback does not run and the result is empty.
```

Weak:

```silk,ignore
/// # Gotchas
///
/// Be careful with edge cases.
```

Do not invent a gotcha. Do not repeat an ordinary type error. Do not make an unstable implementation
accident part of the public contract.

## Examples

An example must teach a fact that prose and the declaration cannot show as clearly. Examples are
optional, including for public APIs.

Prefer a complete, self-contained program that a reader can copy, build, and run. Use a sequence of
statements that is legal unchanged inside a function only when a program's setup would obscure the
behavior. Such a sequence uses only names and types that the adjacent text defines, contains no
pseudocode, `...`, or placeholder APIs, and is marked `silk,ignore` and checked by hand inside a
minimal program, because doctest compiles each unmarked fence as a whole program in a separate
package and so fails on fragments, hidden imports, placeholders, and private APIs. The standard
library uses complete programs only. Do not publish bare call lists; put exact signatures in prose.

Every example:

- has a short, result-oriented `##` title, never “Example”, “Basic usage”, or “Syntax”, and
  different from its neighbors' titles, such as “Use an absent fallback”;
- shows one focused scenario and the distinctive behavior of the documented API;
- makes its result observable: in `main`, return `1` when a check fails and `0` at the end;
- is `silk format` output; and
- runs successfully when it has executable behavior (`silk doctest --stdlib` only compiles).

Use short comments inside an example when they explain ownership transfer, control flow, failure,
or another fact that syntax does not show. Use prose before code only for a decision the code cannot
show; do not describe each line afterward. Order examples from the most common to the most
specialized case.

### Owner imports

Import the owner type of an inherent operation and qualify the operation through it, as
[STYLE-003](style-guide.md#style-003--examples-import-the-owner-type-and-qualify-operations-through-it)
defines: write `List<i32>.length(&values)`, not `length(&values)`. This is mandatory in official
documentation examples.

### Pipe operator

Use `|>` when data flows through one or more operations. A pipe shows operation order and keeps the
actor name visible.

For example, write `move present |> Option<i32>.unwrapOr(0)` for an owned option. Use
`|> Effect.provideMut(...)` to supply an Effect requirement.

Do not use `|>` when the result is not valid Silk or when a direct call is clearer. A lexical borrow
may flow through a pipeline when the next callable expects that borrowed view. Prefer the form that
makes the operation order clearest.

## ASD-STE100 Simplified Technical English

Write doc-comment text in ASD-STE100 Simplified Technical English (STE). Use
[ASD-STE100 Issue 9](https://www.asd-ste100.org/assets/files/ASD-STE100_ISSUE9.pdf), dated
15 January 2025. The official standard is the authority. This summary does not replace it.

This requirement applies to summaries, section text, example titles, comments in examples, and link
descriptions. Silk identifiers and established programming terms are technical nouns or technical
verbs. Use each technical term with one meaning.

At minimum:

- Use an approved word for its approved meaning and part of speech, and one term for one concept.
- Use active voice unless the actor is unknown or not important, and present tense for descriptions.
- Put a condition before its result when the condition controls interpretation.
- Put one topic in each sentence. Use at most 20 words in an instruction, warning, or caution, 25 in
  a descriptive sentence, and six sentences in a paragraph.
- Do not omit an article, noun, or verb to shorten a sentence.
- Do not use contractions, filler such as “simply”, “just”, “obviously”, or “basically”, or an
  `-ing` word that STE does not approve unless it is an established technical term.

Use exact conditions and quantities.
Do not use “sometimes”, “usually”, or “may” for deterministic behavior.
Do not describe an API as “fast”, “safe”, or “lightweight” without a precise guarantee.

Format identifiers, values, and short expressions as code. Examples include `Option.none`,
`usize.ZERO`, and `List.get`.

## API families

Put the complete shared model on the central type, interface, service, or module. Each member still
carries the shared facts that control its own correct use, but not unrelated parts of the model:
the goal is independent understanding, not identical comments.

## Authoring and review workflow

Documentation is part of the public contract. Develop it from the same evidence as code.

1. Read the declaration and implementation.
2. Inspect tests, real call sites, and related APIs.
3. Write the module header, then a standalone summary for each public member.
4. Add only the sections that teach selection, behavior, hazards, or use.
5. Check each behavioral statement against implementation and tests, and the text against
   ASD-STE100.
6. Review the rendered comment as a reader who arrived directly at the symbol.

When implementation, tests, and prose disagree, do not guess. Resolve the public contract before
publication.
