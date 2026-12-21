# ava2 default apps staging: build (when needed) + copy into src-tauri/resources/apps/<id>/.
#
# Shared by publish.ps1 (release packaging) and dev.ps1 (dev shell bundling) so the
# default app list has a single source of truth. The sidecar seeds these into
# <ONION_HOME>/apps at startup (first-run full seed + top-up of missing entries).
#
# An app is one of:
#   - built:  has build.mjs -> `node build.mjs` produces dist/ (manifest.json + entry)
#   - static: manifest.json + entry at the app root (e.g. app-devkit with skills/)
#             -> the app directory itself is the distributable product
#
# Usage:
#   .\scripts\stage-apps.ps1            # build only apps whose dist/manifest.json is missing
#   .\scripts\stage-apps.ps1 -Rebuild   # force rebuild of all built apps (publish path)

param(
    [switch]$Rebuild = $false
)

$ErrorActionPreference = "Stop"

$Root = Split-Path $PSScriptRoot -Parent            # ava2/
$StagedApps = Join-Path $Root "src-tauri\resources\apps"

# 默认安装的 App（随安装包分发，边车启动时播种/补装进 <ONION_HOME>/apps）。
$DefaultApps = @(
    "chatapp",
    "file-explorer",
    "file-viewer",
    "task-manager",
    "model-manager",
    "skills-manager",
    "app-devkit"
)

New-Item -ItemType Directory -Path $StagedApps -Force | Out-Null

foreach ($app in $DefaultApps) {
    $appDir = Join-Path $Root "apps\$app"
    $build = Join-Path $appDir "build.mjs"
    $dist = Join-Path $appDir "dist"
    $distManifest = Join-Path $dist "manifest.json"
    $source = $null
    if (Test-Path $build) {
        if ($Rebuild -or -not (Test-Path $distManifest)) {
            Push-Location $appDir
            try {
                node build.mjs
                if ($LASTEXITCODE -ne 0) { throw "app build failed: $app" }
            } finally { Pop-Location }
        }
        if (-not (Test-Path $distManifest)) {
            throw "staged dist missing for $app (build produced no dist/manifest.json)"
        }
        $source = $dist
    } elseif (Test-Path (Join-Path $appDir "manifest.json")) {
        # 静态 App：源码目录即产物（manifest + 入口 + 资源，如 skills/）。
        $source = $appDir
    } else {
        throw "default app not found: apps\$app (needs build.mjs or manifest.json)"
    }
    $target = Join-Path $StagedApps $app
    if (Test-Path $target) { Remove-Item $target -Recurse -Force }
    Copy-Item $source $target -Recurse
    Write-Host "staged apps/$app -> $target"
}
