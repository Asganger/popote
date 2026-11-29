# Build de release signé de Popote: deux installateurs NSIS.
#
#   - complet (avec bundle-data/): première installation, fournit les données
#     de départ dans %APPDATA%\Popote;
#   - léger (sans bundle-data/): mises à jour automatiques
#     (tauri-plugin-updater), référencé par latest.json.
#
# Les deux builds produisent le même nom de fichier: le complet est mis de
# côté sous un autre nom avant le build léger. Résultat dans
# target\release-v<version>\.
#
# Prérequis: Node, Rust, et dans le shell (jamais dans le dépôt):
#   $env:TAURI_SIGNING_PRIVATE_KEY_PATH     = "$env:APPDATA\popote-signing-key.key"
#   $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = "<mot de passe>"
#
# Usage, depuis la racine du dépôt ou ailleurs:
#   powershell -ExecutionPolicy Bypass -File scripts\release.ps1

$ErrorActionPreference = 'Stop'

$racine = Split-Path -Parent $PSScriptRoot
$bundleData = Join-Path $racine 'bundle-data'
$dossierNsis = Join-Path $racine 'target\release\bundle\nsis'

function Stop-Release([string]$message) {
    Write-Host "ERREUR: $message" -ForegroundColor Red
    exit 1
}

function Invoke-Build([string]$libelle) {
    Write-Host ""
    Write-Host "=== Build $libelle ===" -ForegroundColor Cyan
    Push-Location $racine
    try {
        npm run build
        if ($LASTEXITCODE -ne 0) { Stop-Release "npm run build ($libelle) a échoué (code $LASTEXITCODE)." }
    } finally {
        Pop-Location
    }
}

# --- Vérifications --------------------------------------------------------

if (-not $env:TAURI_SIGNING_PRIVATE_KEY_PATH) {
    Stop-Release 'TAURI_SIGNING_PRIVATE_KEY_PATH n''est pas défini (chemin de la clé privée, ex. %APPDATA%\popote-signing-key.key).'
}
if (-not (Test-Path -LiteralPath $env:TAURI_SIGNING_PRIVATE_KEY_PATH -PathType Leaf)) {
    Stop-Release "Clé privée introuvable: $env:TAURI_SIGNING_PRIVATE_KEY_PATH"
}
if (-not $env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD) {
    Stop-Release 'TAURI_SIGNING_PRIVATE_KEY_PASSWORD n''est pas défini (mot de passe de la clé privée).'
}
if (-not (Test-Path -LiteralPath (Join-Path $bundleData 'popote.db') -PathType Leaf)) {
    Stop-Release "bundle-data\popote.db introuvable: le build complet n'aurait pas de données de départ."
}

$config = Get-Content -LiteralPath (Join-Path $racine 'popote-app\tauri.conf.json') -Raw -Encoding UTF8 | ConvertFrom-Json
$version = $config.version
$nom = "Popote_${version}_x64-setup.exe"
$installateur = Join-Path $dossierNsis $nom
$sortie = Join-Path $racine "target\release-v$version"

Write-Host "Popote $version" -ForegroundColor Cyan
New-Item -ItemType Directory -Force -Path $sortie | Out-Null

# --- 1. Build complet (avec bundle-data/) --------------------------------

Invoke-Build 'complet (avec bundle-data)'
foreach ($f in @($installateur, "$installateur.sig")) {
    if (-not (Test-Path -LiteralPath $f)) { Stop-Release "Fichier attendu absent après le build complet: $f" }
}
$complet = Join-Path $sortie "Popote_${version}_x64-setup-complet.exe"
Copy-Item -LiteralPath $installateur -Destination $complet -Force
Copy-Item -LiteralPath "$installateur.sig" -Destination "$complet.sig" -Force

# --- 2. Build léger (sans bundle-data/) ----------------------------------
# bundle-data/ est déplacé hors du dépôt (simple renommage sur le même
# disque) et toujours remis en place, même si le build échoue.

$cache = Join-Path ([System.IO.Path]::GetTempPath()) ("popote-bundle-data-" + (Get-Date -Format 'yyyyMMdd-HHmmss'))
Write-Host ""
Write-Host "bundle-data\ mis de côté dans $cache" -ForegroundColor DarkGray
Move-Item -LiteralPath $bundleData -Destination $cache
try {
    Invoke-Build 'léger (sans bundle-data, mises à jour)'
} finally {
    Move-Item -LiteralPath $cache -Destination $bundleData
    Write-Host "bundle-data\ restauré" -ForegroundColor DarkGray
}
foreach ($f in @($installateur, "$installateur.sig")) {
    if (-not (Test-Path -LiteralPath $f)) { Stop-Release "Fichier attendu absent après le build léger: $f" }
}
$leger = Join-Path $sortie $nom
Copy-Item -LiteralPath $installateur -Destination $leger -Force
Copy-Item -LiteralPath "$installateur.sig" -Destination "$leger.sig" -Force

# --- Résumé ---------------------------------------------------------------

function Get-TailleMo([string]$chemin) {
    '{0:N1} Mo' -f ((Get-Item -LiteralPath $chemin).Length / 1MB)
}

Write-Host ""
Write-Host "=== Installateurs produits ($sortie) ===" -ForegroundColor Green
Write-Host "Complet (première installation): $complet ($(Get-TailleMo $complet))"
Write-Host "Léger (mises à jour, latest.json): $leger ($(Get-TailleMo $leger))"
Write-Host "Signature du léger, pour latest.json: $leger.sig"
Write-Host ""
Write-Host "=== Étapes manuelles ===" -ForegroundColor Yellow
Write-Host "1. Commiter et pousser la version $version (tauri.conf.json et popote-app\Cargo.toml)."
Write-Host "2. Rédiger latest.json dans $sortie (format: CLAUDE.md, section Mises à jour):"
Write-Host "   version `"$version`", signature = contenu de $nom.sig,"
Write-Host "   url https://github.com/Asganger/popote/releases/download/v$version/$nom"
Write-Host "3. Créer la release GitHub v$version et y joindre les trois fichiers, par exemple:"
Write-Host "   gh release create v$version `"$leger`" `"$complet`" `"$(Join-Path $sortie 'latest.json')`" --title `"Popote $version`" --notes `"…`""
Write-Host "   (ou sur https://github.com/Asganger/popote/releases/new; ne pas la marquer préliminaire)"
Write-Host "4. Vérifier: https://github.com/Asganger/popote/releases/latest/download/latest.json"
