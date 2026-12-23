[CmdletBinding(DefaultParameterSetName="Store")]
param(
    [Parameter(Mandatory,ParameterSetName="Preview")][switch]$Preview,
    [Parameter(Mandatory,ParameterSetName="Store")][string]$IdentityName,
    [Parameter(Mandatory,ParameterSetName="Store")][string]$Publisher,
    [Parameter(Mandatory,ParameterSetName="Store")][string]$PublisherDisplayName,
    [Parameter(ParameterSetName="Preview")][switch]$UseExistingBuild
)
$ErrorActionPreference = 'Stop'
Set-StrictMode -Version Latest
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
Push-Location $root
try {
    $tool = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
        Sort-Object { [version]$_.Directory.Parent.Name } -Descending | Select-Object -First 1
    if (!$tool) { throw 'Install Windows SDK with x64 MakeAppx.' }
    $version = (Get-Content package.json -Raw | ConvertFrom-Json).version
    $tauri = (Get-Content src-tauri/tauri.conf.json -Raw | ConvertFrom-Json).version
    $cargoVersion = (Select-String -Path src-tauri/Cargo.toml -Pattern '^version = "([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
    if ($version -ne $tauri -or $version -ne $cargoVersion -or $version -notmatch '^\d+\.\d+\.\d+$') { throw 'Align package, Tauri and Cargo versions first.' }
    $kind = 'Store'
    if ($Preview) {
        $IdentityName = 'Decibeat.LocalPreview'
        $Publisher = 'CN=Decibeat Local Preview'
        $PublisherDisplayName = 'Decibeat Local Preview'
        $kind = 'LOCAL-ONLY'
    } elseif ($IdentityName -notmatch '^[a-z0-9.-]{3,50}$' -or $Publisher -notmatch '^CN=.+' -or
              "$IdentityName $Publisher $PublisherDisplayName" -match 'REPLACE_WITH|LocalPreview|Local Preview' -or !$PublisherDisplayName.Trim()) { throw 'Use exact Partner Center identity fields.' }
    if (!$UseExistingBuild) {
        & .\node_modules\.bin\tauri.cmd build --no-bundle -- --locked
        if ($LASTEXITCODE) { throw 'Tauri build failed.' }
    }
    $exe = Get-Item src-tauri/target/release/decibeat.exe
    if ($exe.VersionInfo.ProductVersion -ne $version) { throw 'Executable version mismatch.' }
    $out = Join-Path $root "packaging\out\$kind-$version-$([guid]::NewGuid().ToString('N').Substring(0,8))"
    $stage = Join-Path $out 'stage'
    $assets = New-Item -ItemType Directory -Path "$stage\Assets" -Force
    Copy-Item $exe.FullName "$stage\Decibeat.exe"
    & "$PSScriptRoot\Notices.ps1" -Destination "$stage\ThirdPartyNotices.txt"
    [xml]$xml = Get-Content "$PSScriptRoot\AppxManifest.xml" -Raw -Encoding UTF8
    $xml.Package.Identity.SetAttribute('Name',$IdentityName)
    $xml.Package.Identity.SetAttribute('Publisher',$Publisher)
    $xml.Package.Identity.SetAttribute('Version',"$version.0")
    $xml.Package.Properties.PublisherDisplayName = $PublisherDisplayName
    $xml.Save("$stage\AppxManifest.xml")
    Add-Type -AssemblyName System.Drawing
    $icon = [Drawing.Image]::FromFile("$root\src-tauri\icons\icon.png")
    function Write-DecibeatLogo([string]$path,[int]$width,[int]$height) {
        $bmp = [Drawing.Bitmap]::new($width,$height)
        $g = [Drawing.Graphics]::FromImage($bmp)
        try {
            $g.InterpolationMode = [Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.PixelOffsetMode = [Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $g.DrawImage($icon,[int](($width-$height)/2),0,$height,$height)
            $bmp.Save($path,[Drawing.Imaging.ImageFormat]::Png)
        } finally { $g.Dispose(); $bmp.Dispose() }
    }
    try {
        foreach ($scale in 1,2,4) {
            $suffix = if ($scale -eq 1) { '' } else { ".scale-$($scale*100)" }
            Write-DecibeatLogo "$assets\StoreLogo$suffix.png" (50*$scale) (50*$scale)
            Write-DecibeatLogo "$assets\Square44x44Logo$suffix.png" (44*$scale) (44*$scale)
            Write-DecibeatLogo "$assets\Square150x150Logo$suffix.png" (150*$scale) (150*$scale)
            Write-DecibeatLogo "$assets\Wide310x150Logo$suffix.png" (310*$scale) (150*$scale)
        }
        Write-DecibeatLogo "$out\ListingLogo.png" 300 300
    } finally { $icon.Dispose() }
    $package = "$out\Decibeat-$version-x64-$kind.msix"
    & $tool.FullName pack /d $stage /p $package
    if ($LASTEXITCODE) { throw 'MSIX validation failed.' }
    & $tool.FullName unpack /p $package /d "$out\verified"
    if ($LASTEXITCODE) { throw 'MSIX extraction failed.' }
    foreach ($file in Get-ChildItem $stage -File -Recurse) {
        $dest = $file.FullName.Replace($stage,"$out\verified")
        if ((Get-FileHash $file.FullName).Hash -ne (Get-FileHash $dest).Hash) { throw "Mismatch for $dest" }
    }
    (Get-FileHash $package).Hash | Set-Content "$package.sha256" -Encoding ascii
    Write-Output "Verified unsigned $kind package $package"
} finally { Pop-Location }


