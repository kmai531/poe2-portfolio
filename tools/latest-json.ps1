# Writes the updater manifest (latest.json) for one Windows release:
#   ./tools/latest-json.ps1 -Version 0.3.0 -Signature path\to\setup.exe.sig -Url https://.../PoE2-Portfolio-setup.exe
# Installed apps read it from releases/latest/download/latest.json (see tauri.conf.json).
param(
  [Parameter(Mandatory)] [string] $Version,
  [Parameter(Mandatory)] [string] $Signature,
  [Parameter(Mandatory)] [string] $Url,
  [string] $Notes = "See the release page for what changed.",
  [string] $Out = "latest.json"
)
$manifest = [ordered]@{
  version   = $Version
  notes     = $Notes
  pub_date  = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
  platforms = [ordered]@{
    "windows-x86_64" = [ordered]@{
      signature = (Get-Content -Raw $Signature).Trim()
      url       = $Url
    }
  }
}
$json = $manifest | ConvertTo-Json -Depth 5
# UTF-8 without a byte-order mark: the updater parses this file as plain JSON.
$path = if ([System.IO.Path]::IsPathRooted($Out)) { $Out } else { Join-Path (Get-Location) $Out }
[System.IO.File]::WriteAllText($path, $json, (New-Object System.Text.UTF8Encoding $false))
Write-Host "wrote $Out for $Version"
