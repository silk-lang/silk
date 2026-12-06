# Silk standard library

The native compiler loads the modules under `silk/` from the directory given with `--stdlib`; an
installed `silk` finds them at `lib/silk/stdlib`. Their public API documentation lives in the
`//!` and `///` comments of the sources; [DOCUMENTATION.md](./DOCUMENTATION.md) gives the workflow
for those comments, and the [language reference](../reference/index.md) covers the language.

Regenerate the IDNA tables in `silk/text/idna_data.silk` with `scripts/unicode/generate-idna`.
