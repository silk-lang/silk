---
bump: minor
---

Support `silk.system.subprocess` on `x86_64-pc-windows-msvc` and add portable pipe helpers `Subprocess.readPipe`, `Subprocess.writePipe`, `Subprocess.waitReadable`, and `PipeTransfer`.

## Migration

Add `SubprocessOperation.Read` and `SubprocessOperation.Write` arms to any exhaustive `match` on `SubprocessOperation`.
