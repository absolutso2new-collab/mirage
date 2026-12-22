$ErrorActionPreference = "Continue"
$refsDir = Join-Path $PSScriptRoot "..\references"
New-Item -ItemType Directory -Force -Path $refsDir | Out-Null

$repos = @(
    @{ Name = "AyuGramDesktop"; Url = "https://github.com/AyuGram/AyuGramDesktop.git" },
    @{ Name = "materialgram";   Url = "https://github.com/kukuruzka165/materialgram.git" },
    @{ Name = "grammers";       Url = "https://codeberg.org/Lonami/grammers.git" },
    @{ Name = "tgcli";          Url = "https://github.com/dgrr/tgcli.git" }
)

foreach ($repo in $repos) {
    $target = Join-Path $refsDir $repo.Name
    if (Test-Path $target) {
        Write-Host "[SKIP] $($repo.Name) already exists"
    } else {
        Write-Host "[CLONE] $($repo.Name) from $($repo.Url)..."
        git clone --depth=1 --no-recurse-submodules $repo.Url $target
        if ($LASTEXITCODE -eq 0) {
            Write-Host "[OK] $($repo.Name) cloned"
        } else {
            Write-Host "[FAIL] Failed to clone $($repo.Name) (exit code: $LASTEXITCODE)"
        }
    }
}
