---
bump: patch
---

`silk cc` compiles more of OpenSSL and Ghostty, and finds its C headers on Windows:

- A row of a file-scope multidimensional array (`(T *)table[1]`, `table[1]`), an element of one (`&table[1][2]`) and a member of an array element (`&groups[2].id`) are address constants in static initializers.
- A struct or union cast to its own type, as in `(T)(T){ .size = sizeof(T) }`, is accepted as a no-op, as clang and GCC do.
- The compiler finds its shipped C headers and runtime next to the executable the system names, so an installed toolchain on Windows (where argv[0] holds `\` and a drive letter) finds them.
