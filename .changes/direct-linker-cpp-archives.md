---
bump: patch
---

The direct Linux linker now links C and C++ native archives that need libgcc, `STB_GNU_UNIQUE` symbols, the libgcc_s unwinder and thread-local storage: it finds GCC's `libgcc.a`, relaxes local-dynamic TLS and general-dynamic TLS (to initial exec for variables a shared library defines), and accepts `@dtpoff` accesses. Packages that link Dawn through the direct linker now build and run.

`silk cc` now accepts clang's `#embed` parameter `clang::offset(N)`, which skips the first N bytes of the embedded file.
