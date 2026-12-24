# std.toml

`toml.parse(alloc, source)` checks UTF-8 and returns the owned `TomlDoc`
used by `std.schema.toml`. Read tables with `root` and `findTableKey`,
checking for `TOML_NONE` before passing IDs to `getNode`, `nodeKey` or
`nodeStr`. Use `decode` or `decodeWithSpec` when the shape is known.

`toml.stringify(&doc, &mut out)` appends one document to a `ByteBuf` and
restores the original length on failure. Each section emits ordinary keys
before child sections and arrays of tables. Inline tables remain inline.
`toml.writeStr(&mut out, text)` appends a quoted basic string for use in
handwritten output.

The document uses strings, integers, floats, booleans, arrays and tables.
Date and time values are outside this model. Comments, numeric spelling and
whitespace are discarded. Finite floats use the same formatter as JSON, with
up to 16 significant digits. Some floating values can round on conversion.
Keep integer values within the TOML signed 64-bit range for interoperability.
