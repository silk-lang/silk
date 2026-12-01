# XML conformance

The `ci` package's `conformance xml` task checks `silk.xml.document` against the W3C XML
Conformance Test Suite (`xmlts20130923`, pinned by SHA-256). CI does not run it. Run it by hand
after a change to `stdlib/silk/xml/`.

## Running

From the repository root, with the compiler to test:

```sh
silk task --manifest-path ci/silk.toml --stdlib stdlib --progress never conformance xml --compiler "$(command -v silkc)" --clang "$(command -v clang)"
```

The task builds `src/main.silk` with that compiler, downloads the suite once into its step cache,
and runs every selected case, in cached batches on every processor. The runner prints `OK` or
`ERR` for each document, and the document's canonical form when asked; the task, built by the
pinned seed, compares them with the suite's expectations and prints every failure.

The selection is the one that applies to a namespace-aware, non-validating XML 1.0 Fifth Edition
and Namespaces 1.0 processor that never reads external entities. These cases are skipped:

- XML 1.1 and Namespaces 1.1;
- rules of earlier editions only;
- cases for processors that are not namespace-aware;
- optional errors (`TYPE="error"`);
- not-well-formed cases whose error is in an external entity, which the parser never reads.

`valid` and `invalid` cases must parse, and `not-wf` cases must fail. The 117 standalone `valid`
cases of James Clark's XMLTEST with an `OUTPUT` file must also print that output: the suite's
pre-C14N canonical form, with normalized attributes, entity expansion, processing instructions and
notation declarations. It is a test format, not W3C Canonical XML and not a public serializer.
All 1899 selected cases pass. The catalogs are read with a scanner of their `TEST` tags, never
with the parser under test.

The parser does not fetch external subsets or external entities. Use
`XmlDocument.skippedExternalContent` and `XmlDocument.skippedEntities` before relying on a tree or
attribute value being complete. It reports notation and unparsed-entity identifiers through
`notations` and `unparsedEntities`.

Specification anchors:

- [XML 1.0, non-validating processors](https://www.w3.org/TR/xml/#proc-types)
- [Parameter entities and internal-subset restrictions](https://www.w3.org/TR/xml/#sec-prolog-dtd)
- [Conditional sections](https://www.w3.org/TR/xml/#sec-condition-sect)
- [Notation declarations](https://www.w3.org/TR/xml/#Notations)
- [Namespaces in XML 1.0](https://www.w3.org/TR/REC-xml-names/)
