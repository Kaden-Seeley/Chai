param(
  [string]$Notes = "",
  [string]$NotesFile = "",
  [switch]$NoUpload
)

$ErrorActionPreference = 'Stop'
Set-Location (Split-Path -Parent $PSScriptRoot)

function Fail($msg) { Write-Host "error: $msg" -ForegroundColor Red; exit 1 }

function Invoke-Quiet([string]$exe, [string[]]$arguments) {
  $old = $ErrorActionPreference
  $ErrorActionPreference = 'Continue'
  try { & $exe @arguments *> $null } finally { $ErrorActionPreference = $old }
  return $LASTEXITCODE
}

$cfg = Get-Content chai-release.toml -Raw
if ($cfg -notmatch '(?m)^\s*repo\s*=\s*"([^"]+)"' ) {
  Fail 'Updates aren''t set up yet. Run: cargo run --bin chai-release -- setup <owner/repo>'
}
$repo = $Matches[1]
if (-not (Test-Path release-key.secret)) {
  Fail 'release-key.secret is missing. Restore your backup, or run setup again (installed copies would then need a manual reinstall).'
}
$version = (Select-String -Path Cargo.toml -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1).Matches[0].Groups[1].Value
$tag = "v$version"
if ($NotesFile -and -not (Test-Path $NotesFile)) { Fail "Notes file not found: $NotesFile" }

if (-not $NoUpload) {
  if (-not (Get-Command gh -ErrorAction SilentlyContinue)) {
    Fail 'GitHub CLI not found. Install it with "winget install GitHub.cli", then run "gh auth login".'
  }
  if ((Invoke-Quiet gh @('auth', 'status')) -ne 0) { Fail 'GitHub CLI isn''t signed in. Run "gh auth login".' }
  if ((Invoke-Quiet gh @('release', 'view', $tag, '--repo', $repo)) -eq 0) {
    Fail "Release $tag already exists on $repo. Raise the version in Cargo.toml first."
  }
}

$env:CHAI_GA_ID = ''
$env:CHAI_GA_SECRET = ''
if (Test-Path analytics.secret.toml) {
  $ga = Get-Content analytics.secret.toml -Raw
  if ($ga -match '(?m)^\s*ga_measurement_id\s*=\s*"([^"]+)"') { $env:CHAI_GA_ID = $Matches[1] }
  if ($ga -match '(?m)^\s*ga_api_secret\s*=\s*"([^"]+)"') { $env:CHAI_GA_SECRET = $Matches[1] }
}
if (-not ($env:CHAI_GA_ID -and $env:CHAI_GA_SECRET)) {
  Write-Host 'analytics.secret.toml is missing or empty, so this release won''t count users.' -ForegroundColor Yellow
}

Write-Host "Building Chai $version..." -ForegroundColor Cyan
cargo build --release
if ($LASTEXITCODE) { Fail 'The build failed.' }

New-Item -ItemType Directory -Force dist | Out-Null
Remove-Item dist\* -Force -ErrorAction SilentlyContinue
Copy-Item target\release\chai.exe dist\Chai.exe -Force
Copy-Item target\release\chai_installer.exe dist\chai_installer.exe -Force

Write-Host 'Signing...' -ForegroundColor Cyan
$signArgs = @('run', '--release', '--quiet', '--bin', 'chai-release', '--', 'sign', 'dist\Chai.exe', '--out', 'dist\latest.json')
if ($NotesFile) { $signArgs += @('--notes-file', $NotesFile) } elseif ($Notes) { $signArgs += @('--notes', $Notes) }
& cargo @signArgs
if ($LASTEXITCODE) { Fail 'Signing failed.' }

& cargo run --release --quiet --bin chai-release -- verify dist\latest.json dist\Chai.exe
if ($LASTEXITCODE) { Fail 'The signed release didn''t verify.' }

if ($NoUpload) {
  Write-Host "`nDone. Upload dist\chai_installer.exe, dist\Chai.exe and dist\latest.json to a release tagged $tag on https://github.com/$repo/releases" -ForegroundColor Green
  exit 0
}

Write-Host "Publishing $tag to $repo..." -ForegroundColor Cyan
$ghArgs = @('release', 'create', $tag, 'dist\chai_installer.exe', 'dist\Chai.exe', 'dist\latest.json', '--repo', $repo, '--title', "Chai $version", '--latest')
if ($NotesFile) { $ghArgs += @('--notes-file', $NotesFile) }
elseif ($Notes) { $ghArgs += @('--notes', $Notes) }
else { $ghArgs += @('--notes', "Chai $version") }
& gh @ghArgs
if ($LASTEXITCODE) { Fail 'Uploading to GitHub failed.' }

Write-Host "`nPublished Chai $version. Installed copies will update on their next launch." -ForegroundColor Green
Write-Host "Share this download link: https://github.com/$repo/releases/latest/download/chai_installer.exe"
