#!/usr/bin/env bash
# Uses the already-built N1, never builds another compiler or runs the native corpus.
set -uo pipefail
compiler=$1
export SILK_CLANG="$SILK_TEST_CLANG"
out=$2
mkdir -p "$out"
git rev-parse HEAD > "$out/source-commit.txt"
printf 'program\tcompile\tpe-imports\texecution\n' > "$out/results.tsv"
failed=0
for program in hello hello-speed storage host-check providers process console resolver sockets trust https native-thread-spawn-join native-thread-cross-wake atomic-wait-notify native-termination-source-trap stderr-locked-message websocket-relay; do
  source="$PWD/compiler/fixtures/windows-runtime/$program.silk"
  optimization=none
  allowed_dlls='Name: (kernel32|ntdll)\.dll'
  case "$program" in
    process)
      source="$PWD/compiler/fixtures/windows-process/provider.silk"
      allowed_dlls='Name: (kernel32|ntdll|bcryptprimitives)\.dll'
      ;;
    hello-speed)
      source="$PWD/compiler/fixtures/windows-runtime/hello.silk"
      optimization=speed
      ;;
    native-termination-source-trap|stderr-locked-message)
      source="$PWD/corpus/native/$program/main.silk"
      ;;
    websocket-relay)
      source="$PWD/corpus/native/$program/main.silk"
      allowed_dlls='Name: (kernel32|ntdll|ws2_32|bcryptprimitives|api-ms-win-core-synch-l1-2-0)\.dll'
      ;;
    native-thread-*|atomic-*)
      source="$PWD/corpus/native/$program/main.silk"
      allowed_dlls='Name: (kernel32|ntdll|api-ms-win-core-synch-l1-2-0)\.dll'
      ;;
  esac
  package="$out/$program-package"
  mkdir -p "$package/src"
  cp "$source" "$package/src/main.silk"
  cat > "$package/silk.toml" <<EOF
[package]
name = "windows-$program-fixture"
version = "0.0.0"
silk-version = "0.0.0"
EOF
  cat > "$package/build.silk" <<'PLAN'
import silk.build.plan { Plan }
import silk.build.step { sourcePath }
pub const PLAN: Plan = Plan.empty()
PLAN
  if [ "$program" = trust ] || [ "$program" = https ]; then
    python3 - "$package/crypt32.def" <<'PY'
from pathlib import Path
import re
import sys
import textwrap
source = Path('compiler/src/driver/WindowsLink.silk').read_text()
definition = re.search(r'fn crypt32\(\).*?return """(.*?)"""', source, re.S)
assert definition, 'Production Crypt32 imports missing'
Path(sys.argv[1]).write_text(textwrap.dedent(definition.group(1)).strip() + '\n')
PY
    llvm-dlltool -m i386:x86-64 -d "$package/crypt32.def" -l "$package/crypt32.lib" || exit 1
  fi
  if [ "$program" = trust ]; then
    printf '  |> Plan.linkObject(sourcePath("companion.obj"))\n  |> Plan.linkArchive(sourcePath("crypt32.lib"))\n' >> "$package/build.silk"
    if ! "$SILK_TEST_CLANG" --target=x86_64-pc-windows-msvc -O2 -ffreestanding -fno-stack-protector \
        -Wall -Wextra -Werror -c compiler/fixtures/windows-runtime/trust-contract.c -o "$package/companion.obj"; then
      printf 'trust\tfail: companion\tnot-checked\tnot-checked\n' >> "$out/results.tsv"
      failed=1
      continue
    fi
    allowed_dlls='Name: (kernel32|ntdll|crypt32)\.dll'
  fi
  if [ "$program" = resolver ] || [ "$program" = sockets ] || [ "$program" = https ]; then
    python3 - "$package/fixture.def" <<'PY'
from pathlib import Path
import re
import sys
import textwrap
source = Path('compiler/src/driver/WindowsLink.silk').read_text()
definition = re.search(r'fn winsock\(\).*?return """(.*?)"""', source, re.S)
assert definition, 'Production Winsock imports missing'
# The independent C oracle uses socket; production creates noninheritable WSASocketW handles.
Path(sys.argv[1]).write_text(textwrap.dedent(definition.group(1)).strip() + '\nsocket\n')
PY
    printf 'LIBRARY kernel32.dll\nEXPORTS\nSetHandleInformation\n' > "$package/fixture-kernel.def"
    if [ "$program" = https ]; then
      cat >> "$package/build.silk" <<'EOF'
  |> Plan.linkArchive(sourcePath("fixture.lib"))
  |> Plan.linkArchive(sourcePath("fixture-kernel.lib"))
  |> Plan.linkArchive(sourcePath("crypt32.lib"))
EOF
    else
      cat >> "$package/build.silk" <<'EOF'
  |> Plan.linkObject(sourcePath("companion.obj"))
  |> Plan.linkArchive(sourcePath("fixture.lib"))
  |> Plan.linkArchive(sourcePath("fixture-kernel.lib"))
EOF
      if ! "$SILK_TEST_CLANG" --target=x86_64-pc-windows-msvc -O2 -ffreestanding -fno-stack-protector \
          -Wall -Wextra -Werror -c "compiler/fixtures/windows-runtime/$program-contract.c" -o "$package/companion.obj"; then
        printf '%s\tfail: companion\tnot-checked\tnot-checked\n' "$program" >> "$out/results.tsv"
        failed=1
        continue
      fi
    fi
    if ! llvm-dlltool -m i386:x86-64 -d "$package/fixture.def" -l "$package/fixture.lib" \
        || ! llvm-dlltool -m i386:x86-64 -d "$package/fixture-kernel.def" -l "$package/fixture-kernel.lib"; then
      printf '%s\tfail: companion\tnot-checked\tnot-checked\n' "$program" >> "$out/results.tsv"
      failed=1
      continue
    fi
    allowed_dlls='Name: (kernel32|ntdll|ws2_32)\.dll'
    if [ "$program" = https ]; then allowed_dlls='Name: (kernel32|ntdll|ws2_32|crypt32|bcryptprimitives|api-ms-win-core-synch-l1-2-0)\.dll'; fi
  fi
  if [ "$program" = console ]; then
    printf 'LIBRARY kernel32.dll\nEXPORTS\nSetStdHandle\nSetConsoleMode\nCreateConsoleScreenBuffer\nReadConsoleOutputCharacterW\nGetConsoleOutputCP\n' > "$package/fixture.def"
    cat >> "$package/build.silk" <<'EOF'
  |> Plan.linkObject(sourcePath("companion.obj"))
  |> Plan.linkArchive(sourcePath("fixture.lib"))
EOF
    if ! "$SILK_TEST_CLANG" --target=x86_64-pc-windows-msvc -O2 -ffreestanding -fno-stack-protector \
        -Wall -Wextra -Werror -c compiler/fixtures/windows-runtime/console-contract.c -o "$package/companion.obj" \
        || ! llvm-dlltool -m i386:x86-64 -d "$package/fixture.def" -l "$package/fixture.lib"; then
      printf 'console\tfail: console oracle\tnot-checked\tnot-checked\n' >> "$out/results.tsv"
      failed=1
      continue
    fi
  fi
  if [ "$program" = process ]; then
    mkdir -p "$package/src/driver"
    cp compiler/src/driver/ProcessImage.silk "$package/src/driver/"
    cat > "$package/host.def" <<'EOF'
LIBRARY kernel32.dll
EXPORTS
GetCurrentProcess
DuplicateHandle
SetConsoleCtrlHandler
GetEnvironmentVariableW
SetLastError
EOF
    llvm-dlltool -m i386:x86-64 -d "$package/host.def" -l "$package/host.lib" || exit 1
    printf '  |> Plan.linkArchive(sourcePath("host.lib"))\n' >> "$package/build.silk"
    printf 'LIBRARY kernel32.dll\nEXPORTS\nGetCommandLineW\nLocalFree\nGetLastError\nSetLastError\nGetEnvironmentVariableW\nGetStdHandle\nReadFile\nWriteFile\nGetCurrentProcess\nIsProcessInJob\nGetModuleFileNameW\nCreateProcessW\nCloseHandle\nSetEvent\nSleep\nExitProcess\n' > "$package/kernel32.def"
    printf 'LIBRARY shell32.dll\nEXPORTS\nCommandLineToArgvW\n' > "$package/shell32.def"
    if ! "$SILK_TEST_CLANG" --target=x86_64-pc-windows-msvc -O2 -ffreestanding -fno-stack-protector \
      -Wall -Wextra -Werror -c compiler/fixtures/windows-process/provider-child.c -o "$package/child.obj" \
      || ! llvm-dlltool -m i386:x86-64 -d "$package/kernel32.def" -l "$package/kernel32.lib" \
      || ! llvm-dlltool -m i386:x86-64 -d "$package/shell32.def" -l "$package/shell32.lib" \
      || ! lld-link /nodefaultlib /subsystem:console /entry:mainCRTStartup "$package/child.obj" \
        "$package/kernel32.lib" "$package/shell32.lib" "/out:$out/process-child.exe"; then
      printf 'process\tfail: child oracle\tnot-checked\tnot-checked\n' >> "$out/results.tsv"
      failed=1
      continue
    fi
  fi
  if [ "$program" = providers ]; then
    printf 'LIBRARY kernel32.dll\nEXPORTS\nCreatePipe\nCloseHandle\nSetStdHandle\n' > "$package/fixture.def"
    cat >> "$package/build.silk" <<'EOF'
  |> Plan.linkObject(sourcePath("companion.obj"))
  |> Plan.linkArchive(sourcePath("fixture.lib"))
EOF
    if ! "$SILK_TEST_CLANG" --target=x86_64-pc-windows-msvc -O2 -ffreestanding \
        -fno-stack-protector -Wall -Wextra -Werror -DSILK_PROVIDER_COMPANION \
        -c compiler/fixtures/windows-runtime/providers-contract.c -o "$package/companion.obj" \
        > "$out/providers-companion.log" 2>&1 \
        || ! llvm-dlltool -m i386:x86-64 -d "$package/fixture.def" -l "$package/fixture.lib"; then
      cat "$out/providers-companion.log"
      printf 'providers\tfail: companion\tnot-checked\tnot-checked\n' >> "$out/results.tsv"
      failed=1
      continue
    fi
    allowed_dlls='Name: (kernel32|ntdll|bcryptprimitives)\.dll'
  fi
  # Retain actual Silk output and the helpers its unoptimized object requires. This inventory
  # distinguishes emitted dependencies from the broader handwritten compiler-rt risk fixture.
  if "${SILK_SEED:?}" task --manifest-path ci/silk.toml --stdlib stdlib --progress never compile --compiler "$compiler" --manifest "$package/silk.toml" \
      --output "$out/$program.ll" --emit llvm-ir --target x86_64-pc-windows-msvc \
      --stdlib "$PWD/stdlib" --optimization "$optimization" --debug false > "$out/$program-ir.log" 2>&1 \
      && "$SILK_TEST_CLANG" --target=x86_64-pc-windows-msvc -O0 -c "$out/$program.ll" -o "$out/$program.obj" \
        > "$out/$program-object.log" 2>&1; then
    llvm-nm --undefined-only "$out/$program.obj" > "$out/$program-undefined.txt"
  else
    cat "$out/$program-ir.log"
    failed=1
  fi
  if "${SILK_SEED:?}" task --manifest-path ci/silk.toml --stdlib stdlib --progress never compile --compiler "$compiler" --manifest "$package/silk.toml" \
      --output "$out/$program.exe" --target x86_64-pc-windows-msvc \
      --stdlib "$PWD/stdlib" --optimization "$optimization" --debug false > "$out/$program-build.log" 2>&1; then
    if llvm-readobj --file-headers --coff-imports "$out/$program.exe" > "$out/$program-pe.txt" \
        && grep -q 'IMAGE_FILE_MACHINE_AMD64' "$out/$program-pe.txt" \
        && grep -q 'IMAGE_SUBSYSTEM_WINDOWS_CUI' "$out/$program-pe.txt" \
        && ! grep 'Name: .*\.dll' "$out/$program-pe.txt" | grep -viE "$allowed_dlls"; then
      printf '%s\tpass\tpass\tnot-checked: requires real Windows\n' "$program" >> "$out/results.tsv"
    else
      printf '%s\tpass\tfail\tnot-checked: invalid PE\n' "$program" >> "$out/results.tsv"
      failed=1
    fi
  else
    printf '%s\tfail\tnot-checked\tnot-checked: compilation failed\n' "$program" >> "$out/results.tsv"
    cat "$out/$program-build.log"
    failed=1
  fi
done
if bash compiler/fixtures/windows-filesystem/cross-build.sh "$compiler" "$out/windows-filesystem"; then
  printf 'filesystem\tpass\tpass\tnot-checked: requires real Windows\n' >> "$out/results.tsv"
else
  printf 'filesystem\tfail\tnot-checked\tnot-checked: cross-build failed\n' >> "$out/results.tsv"
  failed=1
fi
cat "$out/results.tsv"
exit "$failed"
