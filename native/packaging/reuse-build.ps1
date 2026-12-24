# Fetches the installer a pull request's check built and tried, when its files are exactly the ones checked out here.
# Only a finished, green run of this repository's own native.yml counts: a fork can name its files as it likes.
# Usage (from native/): pwsh packaging/reuse-build.ps1 -Repo owner/name. Writes reused=true or false to GITHUB_OUTPUT.
param([Parameter(Mandatory)][string]$Repo)
$ErrorActionPreference = "Stop"
$native = Split-Path $PSScriptRoot -Parent
$tree = (git -C $native rev-parse 'HEAD^{tree}').Trim()
if ($LASTEXITCODE -ne 0 -or $tree -notmatch '^[0-9a-f]{40}$') { throw "could not read the checked out files' id" }
$name = "dawsha-$tree"
$reused = $false
$found = gh api "repos/$Repo/actions/artifacts?name=$name&per_page=20" | ConvertFrom-Json
if ($LASTEXITCODE -ne 0) { throw "could not list the builds" }
foreach ($artifact in $found.artifacts | Where-Object { $_.name -eq $name -and -not $_.expired }) {
  $run = gh api "repos/$Repo/actions/runs/$($artifact.workflow_run.id)" | ConvertFrom-Json
  if ($LASTEXITCODE -ne 0) { throw "could not read the build's run" }
  $ours = $run.repository.full_name -eq $Repo -and $run.head_repository.full_name -eq $Repo
  $green = $run.status -eq 'completed' -and $run.conclusion -eq 'success'
  if (-not ($ours -and $green -and $run.path -eq '.github/workflows/native.yml')) { continue }
  $dist = Join-Path $native "target/dist"
  gh run download $run.id --repo $Repo --name $name --dir $dist
  if ($LASTEXITCODE -ne 0) { throw "could not download the build" }
  # What was uploaded is what was built: the checksums made beside the files still match.
  $sums = @(Get-ChildItem $dist -Filter *.sha256)
  if ($sums.Count -lt 2) { throw "the build has no checksums" }
  foreach ($sum in $sums) {
    $hash, $file = (Get-Content $sum.FullName -Raw).Trim() -split '\s+', 2
    if ((Get-FileHash -Algorithm SHA256 (Join-Path $dist $file)).Hash -ne $hash) { throw "$file does not match its checksum" }
  }
  "Reusing the installer built and tried by $($run.html_url)"
  $reused = $true
  break
}
if (-not $reused) { "No checked build of these files; building them now." }
if ($env:GITHUB_OUTPUT) { "reused=$("$reused".ToLowerInvariant())" >> $env:GITHUB_OUTPUT }
