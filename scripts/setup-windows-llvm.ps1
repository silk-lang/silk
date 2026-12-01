param([string]$ToolsRoot = "$env:USERPROFILE\silk-windows-tools")
# Shared by native Windows CI and the local SDK-free fixtures. Only the tools Silk's builds and
# checks run are unpacked, and the archive is removed after, so a CI cache of the install stays
# small. An install whose receipt names the pinned digest is reused without a download.
$ErrorActionPreference = 'Stop'
$assetName = 'clang+llvm-22.1.8-x86_64-pc-windows-msvc.tar.xz'
$expectedHash = 'd96c2cc1736f4eb7fa43cb9bbdf56d93551a9ae0a9aadb9c99c3c3b2b712a234'
$ToolsRoot = [IO.Path]::GetFullPath($ToolsRoot)
New-Item -ItemType Directory -Force $ToolsRoot | Out-Null
$top = 'clang+llvm-22.1.8-x86_64-pc-windows-msvc'
$install = Join-Path $ToolsRoot $top
$tools = 'clang', 'lld', 'lld-link', 'ld.lld', 'wasm-ld', 'llvm-ar', 'llvm-lib', 'llvm-dlltool', 'llvm-rc',
  'llvm-link', 'llvm-readobj', 'llvm-nm', 'llvm-objdump'
# The receipt is written only after extraction and every required tool check succeeds.
$receipt = Join-Path $install 'silk-portable-sha256.txt'
if (-not (Test-Path -LiteralPath $receipt) -or (Get-Content $receipt -Raw).Trim() -ne $expectedHash) {
  $metadata = & gh api repos/llvm/llvm-project/releases/tags/llvmorg-22.1.8
  if ($LASTEXITCODE) { throw 'Official LLVM 22.1.8 release could not be read.' }
  $release = ($metadata -join "`n") | ConvertFrom-Json
  $assets = @($release.assets | Where-Object name -eq $assetName)
  if ($assets.Count -ne 1) { throw "Pinned stock LLVM archive is unavailable: $assetName" }
  $asset = $assets[0]
  if ($asset.digest -ne "sha256:$expectedHash") { throw 'Release digest differs from the pinned archive.' }
  $archive = Join-Path $ToolsRoot $assetName
  & curl.exe --fail --location --silent --show-error $asset.browser_download_url --output $archive
  if ($LASTEXITCODE) { throw 'LLVM download failed.' }
  if ((Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash.ToLowerInvariant() -ne $expectedHash) {
    Remove-Item -LiteralPath $archive
    throw 'LLVM checksum mismatch.'
  }
  $members = @("$top/lib/clang") + @($tools | ForEach-Object { "$top/bin/$_.exe" })
  & tar.exe -xf $archive -C $ToolsRoot @members
  if ($LASTEXITCODE) { throw 'LLVM extraction failed.' }
  Remove-Item -LiteralPath $archive
}
foreach ($tool in $tools) {
  if (-not (Test-Path -LiteralPath "$install\bin\$tool.exe")) { throw "Missing $tool" }
}
$version = & "$install\bin\clang.exe" --version
if ($LASTEXITCODE -or ($version -join "`n") -notmatch '^clang version 22\.1\.8\b') {
  throw 'Extracted Clang does not report the pinned version.'
}
$expectedHash | Set-Content -Encoding ASCII $receipt
$version
Write-Output "LLVM bin: $install\bin"
