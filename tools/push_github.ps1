# 一键推送 OpPhilon 到 GitHub。
# 用法：在项目根目录执行  powershell -ExecutionPolicy Bypass -File tools\push_github.ps1
# 首次使用前先登录：gh auth login （或设置环境变量 GITHUB_TOKEN）
param(
    [string]$Repo = "https://github.com/XueGaoCat/OpPhilon.git",
    [string]$Message = "OpPhilon: desktop + mobile support"
)
$ErrorActionPreference = "Stop"
Set-Location (Split-Path -Parent $PSScriptRoot)
Set-Location ..

function Fail($msg) { Write-Host "✘ $msg" -ForegroundColor Red; exit 1 }

# 1. 初始化仓库
if (-not (Test-Path ".git")) {
    Write-Host "初始化 git 仓库…" -ForegroundColor Cyan
    git init | Out-Null
}

# 2. 身份（本地提交用，可随意）
git config user.name "OpPhilon" 2>$null
git config user.email "op@philon.local" 2>$null

# 3. 暂存并提交
git add .
git diff --cached --quiet
if ($LASTEXITCODE -ne 0) {
    git commit -m $Message | Out-Null
    Write-Host "✔ 已提交：$Message" -ForegroundColor Green
} else {
    Write-Host "· 无改动可提交" -ForegroundColor DarkGray
}

# 4. 配置远程与主分支
git remote remove origin 2>$null
git remote add origin $Repo
git branch -M main

# 5. 认证检查
$gh = Get-Command gh -ErrorAction SilentlyContinue
$token = $env:GITHUB_TOKEN
if (-not $gh -and -not $token) {
    Fail "未找到 gh 且未设置 GITHUB_TOKEN。请先运行：gh auth login"
}

# 6. 推送
if ($token) {
    $tokenUrl = $Repo -replace '^https://', "https://$($token)@"
    Write-Host "使用 GITHUB_TOKEN 推送…" -ForegroundColor Cyan
    git push -u $tokenUrl main
} else {
    Write-Host "使用 gh 登录态推送…" -ForegroundColor Cyan
    git push -u origin main
}

if ($LASTEXITCODE -ne 0) {
    # 仓库可能不存在，尝试用 gh 创建
    if ($gh) {
        Write-Host "推送失败，尝试创建仓库…" -ForegroundColor Yellow
        gh repo create "XueGaoCat/OpPhilon" --public --source . --push
    } else {
        Fail "推送失败。请确认仓库存在且有推送权限，或运行 gh auth login"
    }
}

Write-Host "✔ 已推送到 $Repo" -ForegroundColor Green
