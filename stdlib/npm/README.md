# Explicit npm settings

Use `std.npm.ini.parse(allocator, source)` to own an npm-style INI document.
The parser accepts a UTF-8 BOM, replaces malformed bytes, handles escaped
comments, quotes and flat sections, and groups repeated `key[]` entries.
A bare switch is true. Use `find`, `findIn` or `items` for typed entries.
Values borrow the document. Raw entries can contain secrets. Keep them private.

Pass a slice of parsed documents to `std.npm.config.flag(files, key)`
or `registryFor(files, packageName)` in ascending priority order. Scoped
settings beat unscoped ones. An invalid scoped registry blocks fallback.
Only explicitly configured HTTPS URLs without user info, queries or fragments
are accepted. Validate trusted destinations separately before network use.
Flags are limited to the switches listed in config.silk.

These functions do no file discovery, credential lookup, environment
substitution or network access. They omit npm defaults, dotted object
expansion, serialization, and command-line argument processing.
