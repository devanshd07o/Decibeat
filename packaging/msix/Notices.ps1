param([Parameter(Mandatory)][string]$Destination)
$ErrorActionPreference = 'Stop'
$records = [Collections.Generic.List[string]]::new()
$records.Add('Decibeat | Third-party software notices')
function Add-DecibeatNotice($name,$license,$directory,$repository) {
    $records.Add("`n===== $name | $license =====")
    if ($license -match 'MPL-2.0' -and $name -match '^([^@]+)@(.+)$') {
        $records.Add("Source code: https://crates.io/crates/$($Matches[1])/$($Matches[2])")
    }
    if ($repository -match '^https://') { $records.Add($repository) }
    $texts = @(Get-ChildItem -LiteralPath $directory -File | Where-Object { $_.Name -match '^(LICEN[CS]E|NOTICE|COPYING|OFL)' })
    if (!$texts.Count) {
        $extra = switch -Regex ($name) {
            '^alloc-stdlib@0\.3\.0$' { 'alloc' }
            '^dasp_sample@0\.11\.0$' { 'dasp' }
            '^webview2-com(-sys)?@0\.39\.1$|^webview2-com-macros@0\.8\.1$' { 'webview' }
            '^selectors@0\.41\.0$' { 'mpl' }
            default { throw "Review upstream license text for $name" }
        }
        $records.Add([IO.File]::ReadAllText("$PSScriptRoot/licenses/$extra.txt"))
    }
    foreach ($file in $texts) {
        $records.Add([IO.File]::ReadAllText($file.FullName))
    }
}
$target = 'x86_64-pc-windows-msvc'
$tree = cargo tree --manifest-path src-tauri/Cargo.toml --locked --offline --target $target -e normal --prefix none --format '{p}'
if ($LASTEXITCODE) { throw 'Dependency graph unavailable' }
$ids = @{}
foreach ($line in $tree) {
    if ($line -match '^(\S+) v(\S+)') { $ids["$($Matches[1])@$($Matches[2])"] = $true }
}
$metadata = cargo metadata --manifest-path src-tauri/Cargo.toml --format-version 1 --locked --offline --filter-platform $target
if ($LASTEXITCODE) { throw 'Dependency metadata unavailable' }
foreach ($pkg in ($metadata | ConvertFrom-Json).packages) {
    $id = "$($pkg.name)@$($pkg.version)"
    if ($pkg.name -ne 'decibeat' -and $ids.ContainsKey($id)) {
        Add-DecibeatNotice $id $pkg.license (Split-Path $pkg.manifest_path) $pkg.repository
    }
}
foreach ($path in 'react','react-dom','@tauri-apps/api','@fontsource-variable/plus-jakarta-sans','.pnpm/scheduler@*/node_modules/scheduler') {
    $dir = (Resolve-Path "node_modules/$path").Path
    $pkg = Get-Content "$dir/package.json" -Raw | ConvertFrom-Json
    Add-DecibeatNotice "$($pkg.name)@$($pkg.version)" $pkg.license $dir ''
}
[IO.File]::WriteAllLines($Destination,$records)
