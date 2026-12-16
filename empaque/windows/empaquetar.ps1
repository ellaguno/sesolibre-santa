# Arma el MSIX para Microsoft Store, que es quien lo firma.
# Uso: empaquetar.ps1 -Exe trineo.exe -Version 1.1.0 -Out trineo.msix
# La identidad sale de las variables MSIX_*, copiadas de Partner Center.
param([string]$Exe, [string]$Version, [string]$Out)
$ErrorActionPreference = "Stop"
function Either($v, $d) { if ($v) { $v } else { $d } }
$dir = Join-Path ([IO.Path]::GetTempPath()) ("msix-" + [guid]::NewGuid())
New-Item -ItemType Directory "$dir/Assets" | Out-Null
Copy-Item $Exe "$dir/trineo.exe"
Copy-Item "$PSScriptRoot/../../LICENSE" $dir
Copy-Item "$PSScriptRoot/../../assets/audio/CREDITOS.md" $dir
$x = Get-Content "$PSScriptRoot/AppxManifest.xml" -Raw
$map = @{
  "@NAME@" = Either $env:MSIX_NAME "SesoLibre.TrineoNocturno"
  "@PUBLISHER@" = Either $env:MSIX_PUBLISHER "CN=PRUEBA"
  "@PUBLISHER_DISPLAY@" = Either $env:MSIX_PUBLISHER_DISPLAY "SesoLibre"
  "@DISPLAY@" = Either $env:MSIX_DISPLAY "Trineo Nocturno"
  "@VERSION@" = $Version
}
foreach ($k in $map.Keys) { $x = $x.Replace($k, [Security.SecurityElement]::Escape($map[$k])) }
[IO.File]::WriteAllText("$dir/AppxManifest.xml", $x)
Add-Type -AssemblyName System.Drawing
$src = [Drawing.Image]::FromFile((Resolve-Path "$PSScriptRoot/../icono.png"))
foreach ($s in @(@("StoreLogo", 50, 50), @("Square44x44Logo", 44, 44), @("Square150x150Logo", 150, 150), @("Wide310x150Logo", 310, 150))) {
  $bmp = New-Object Drawing.Bitmap $s[1], $s[2]
  $g = [Drawing.Graphics]::FromImage($bmp)
  $g.InterpolationMode = "HighQualityBicubic"
  $side = [Math]::Min($s[1], $s[2])
  $g.DrawImage($src, [int](($s[1] - $side) / 2), 0, $side, $side)
  $bmp.Save("$dir/Assets/$($s[0]).png", [Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
}
$make = Get-ChildItem "${env:ProgramFiles(x86)}/Windows Kits/10/bin/10.*/x64/makeappx.exe" | Sort-Object FullName | Select-Object -Last 1
& $make.FullName pack /o /d $dir /p $Out
if ($LASTEXITCODE) { throw "makeappx falló" }
