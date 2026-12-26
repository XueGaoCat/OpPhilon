# Run from any directory. Authentication uses Git, gh or GITHUB_TOKEN.
param(
    [string]$Repo,
    [string]$Message = "OpPhilon: update sources and mobile builds"
)
$ErrorActionPreference = "Stop"

function Invoke-OpPhilonGit {
    & git @args
    if ($LASTEXITCODE -ne 0) { throw "git failed with exit code $LASTEXITCODE" }
}

$originalAuth = $env:OPPHILON_GIT_AUTH
Push-Location -LiteralPath (Split-Path -Parent $PSScriptRoot)
try {
    if (!(Test-Path -LiteralPath Cargo.toml) -or !(Test-Path -LiteralPath .gitignore)) {
        throw "Missing project root or .gitignore"
    }
    if (!(Test-Path -LiteralPath .git)) { Invoke-OpPhilonGit init -b master }
    $branch = Invoke-OpPhilonGit branch --show-current
    if (!$branch) { throw "Check out a branch before pushing" }
    if ((Invoke-OpPhilonGit remote) -contains 'origin') {
        if ($Repo -and $Repo -ne (Invoke-OpPhilonGit remote get-url --push origin)) {
            throw "Existing origin differs from -Repo. Check git remote -v before pushing."
        }
    } else {
        if (!$Repo) { $Repo = 'https://github.com/XueGaoCat/OpPhilon.git' }
        Invoke-OpPhilonGit remote add origin $Repo
    }

    Invoke-OpPhilonGit add -A -- .
    git diff --cached --quiet
    if ($LASTEXITCODE -eq 1) {
        Invoke-OpPhilonGit commit -m $Message
    } elseif ($LASTEXITCODE -ne 0) {
        throw "Could not inspect staged files"
    }

    $auth = @()
    $url = Invoke-OpPhilonGit remote get-url --push origin
    if ($url -like 'https://github.com/*') {
        if ($env:GITHUB_TOKEN) {
            $bytes = [Text.Encoding]::UTF8.GetBytes("x-access-token:$env:GITHUB_TOKEN")
            $env:OPPHILON_GIT_AUTH = "Authorization: Basic " + [Convert]::ToBase64String($bytes)
            $auth = @('--config-env=http.https://github.com/.extraheader=OPPHILON_GIT_AUTH')
        } elseif (Get-Command gh -ErrorAction SilentlyContinue) {
            $auth = @('-c', 'credential.https://github.com.helper=!gh auth git-credential')
        }
    }
    Invoke-OpPhilonGit @auth push -u origin $branch
} finally {
    $env:OPPHILON_GIT_AUTH = $originalAuth
    Pop-Location
}
