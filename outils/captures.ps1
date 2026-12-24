# Photographie chaque onglet de Decompii dans les 12 langues, relève les textes coupés faute de place,
# et compare les images à celles de la version précédente.
#
#   powershell -ExecutionPolicy Bypass -File outils\captures.ps1 -Modele <dossier de données>
#
# -Modele : un dossier de données de Decompii (config.json, jeux…), copié pour chaque langue et jamais modifié.
# Résultat : target\captures\<version>\<langue>\<n>.png (bp-<n> en Big Picture, f-<nom> pour les fenêtres), debords-<langue>.txt et rapport.txt.
param(
    [Parameter(Mandatory)][string]$Modele,
    [string]$Exe = "",
    [int]$Attente = 7
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System; using System.Runtime.InteropServices;
public class Fenetre {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr d, uint f);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out R r);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint m, IntPtr w, IntPtr l);
  public struct R { public int l, t, r, b; }
}
'@
[Fenetre]::SetProcessDPIAware() | Out-Null

$racine = (Resolve-Path "$PSScriptRoot\..").Path
# Windows PowerShell ne connaît pas encore $PSScriptRoot dans les valeurs par défaut des paramètres.
if (-not $Exe) { $Exe = "$racine\target\release\decompii.exe" }
$Exe = (Resolve-Path $Exe).Path
$Modele = (Resolve-Path $Modele).Path
$version = (Select-String -Path "$racine\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
$sortie = Join-Path $racine "target\captures\$version"
$langues = 'fr','en','de','es','it','ja','ko','nl','pt','ru','zh-TW','zh-CN'
New-Item -ItemType Directory -Force $sortie | Out-Null

# Page suivante : onglet suivant ; flèche bas : descendre dans les Réglages.
function Envoyer-Touche($h, $code, $scan) {
    [Fenetre]::PostMessage($h, 0x100, [IntPtr]$code, [IntPtr](1 -bor ($scan -shl 16) -bor (1 -shl 24))) | Out-Null
    Start-Sleep -Milliseconds 60
    [Fenetre]::PostMessage($h, 0x101, [IntPtr]$code, [IntPtr](0xC0000001L -bor ($scan -shl 16) -bor (1 -shl 24))) | Out-Null
    Start-Sleep -Milliseconds 700
}
# La fenêtre du processus, attendue jusqu'à vingt secondes de plus.
function Fenetre-De($p) {
    for ($i = 0; $i -lt 40; $i++) {
        $p.Refresh()
        if ($p.HasExited) { throw "Decompii s'est fermé au démarrage" }
        if ($p.MainWindowHandle -ne 0) { return $p.MainWindowHandle }
        Start-Sleep -Milliseconds 500
    }
    throw "pas de fenêtre"
}
function Photographier($h, $fichier) {
    $r = New-Object Fenetre+R
    [Fenetre]::GetWindowRect($h, [ref]$r) | Out-Null
    $image = New-Object Drawing.Bitmap ($r.r - $r.l), ($r.b - $r.t)
    $g = [Drawing.Graphics]::FromImage($image)
    $d = $g.GetHdc(); [Fenetre]::PrintWindow($h, $d, 2) | Out-Null; $g.ReleaseHdc($d)
    $image.Save($fichier); $g.Dispose(); $image.Dispose()
}

foreach ($langue in $langues) {
    $dossier = Join-Path $sortie $langue
    New-Item -ItemType Directory -Force $dossier | Out-Null
    $donnees = Join-Path $env:TEMP "decompii-captures-$langue"
    if (Test-Path $donnees) { Remove-Item -Recurse -Force $donnees }
    Copy-Item -Recurse $Modele $donnees
    $debords = Join-Path $sortie "debords-$langue.txt"
    if (Test-Path $debords) { Remove-Item $debords }
    $env:DECOMPII_DATA = $donnees; $env:DECOMPII_LANGUE = $langue; $env:DECOMPII_DEBORDS = $debords
    $config = Join-Path $donnees 'config.json'
    try {
        # Fenêtre ordinaire, puis Big Picture : les 7 onglets, puis chaque rubrique des Réglages.
        foreach ($grand in $false, $true) {
            $c = Get-Content $config -Raw -Encoding UTF8 | ConvertFrom-Json
            $c | Add-Member -Force big_picture $grand
            [IO.File]::WriteAllText($config, ($c | ConvertTo-Json -Depth 32))
            $prefixe = if ($grand) { 'bp-' } else { '' }
            $p = Start-Process $Exe -PassThru
            try {
                Start-Sleep $Attente; $h = Fenetre-De $p
                for ($n = 0; $n -lt 7; $n++) {
                    Photographier $h (Join-Path $dossier "$prefixe$n.png")
                    Envoyer-Touche $h 0x22 0x51
                }
                Envoyer-Touche $h 0x21 0x49   # retour aux Réglages, le dernier onglet
                for ($n = 7; $n -lt 13; $n++) {
                    Envoyer-Touche $h 0x28 0x50   # flèche bas : la rubrique suivante
                    Start-Sleep 1
                    Photographier $h (Join-Path $dossier "$prefixe$n.png")
                }
            } finally {
                Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; $p.WaitForExit(10000) | Out-Null   # sinon la suivante passerait la main à celle-ci et se fermerait
                Start-Sleep -Milliseconds 500
            }
        }
        # Les fenêtres par-dessus, ouvertes dès le départ (voir DECOMPII_MONTRER dans main.rs).
        foreach ($fenetre in 'quitter', 'notes', 'accueil', 'edition', 'atelier', 'menu') {
            $env:DECOMPII_MONTRER = $fenetre
            $p = Start-Process $Exe -PassThru
            try {
                Start-Sleep $Attente
                Photographier (Fenetre-De $p) (Join-Path $dossier "f-$fenetre.png")
            } finally {
                Stop-Process -Id $p.Id -ErrorAction SilentlyContinue; $p.WaitForExit(10000) | Out-Null   # sinon la suivante passerait la main à celle-ci et se fermerait
                Start-Sleep -Milliseconds 500
            }
        }
    } finally {
        Remove-Item Env:DECOMPII_MONTRER -ErrorAction SilentlyContinue
        Remove-Item -Recurse -Force $donnees -ErrorAction SilentlyContinue
    }
    Write-Host "$langue : fait"
}

# Comparaison avec la version précédente : vignettes de 64 × 36, écart moyen par pixel.
function Ecart($a, $b) {
    $x = New-Object Drawing.Bitmap ([Drawing.Image]::FromFile($a)), 64, 36
    $y = New-Object Drawing.Bitmap ([Drawing.Image]::FromFile($b)), 64, 36
    $somme = 0
    for ($i = 0; $i -lt 64; $i++) { for ($j = 0; $j -lt 36; $j++) {
        $p = $x.GetPixel($i, $j); $q = $y.GetPixel($i, $j)
        $somme += [Math]::Abs($p.R - $q.R) + [Math]::Abs($p.G - $q.G) + [Math]::Abs($p.B - $q.B)
    } }
    $x.Dispose(); $y.Dispose()
    return $somme / (64 * 36 * 3 * 255) * 100
}
$rapport = @("Decompii $version")
$avant = Get-ChildItem (Split-Path $sortie) -Directory | Where-Object Name -ne $version | Sort-Object LastWriteTime | Select-Object -Last 1
foreach ($langue in $langues) {
    $coupes = Join-Path $sortie "debords-$langue.txt"
    if (Test-Path $coupes) { Get-Content $coupes -Encoding UTF8 | ForEach-Object { $rapport += "[$langue] coupé : $_" } }
    if ($avant) {
        Get-ChildItem (Join-Path $sortie $langue) -Filter *.png | ForEach-Object {
            $ancien = Join-Path $avant.FullName "$langue\$($_.Name)"
            if (Test-Path $ancien) {
                $e = Ecart $_.FullName $ancien
                if ($e -gt 2) { $rapport += "[$langue] écran $($_.BaseName) changé de {0:N1} % depuis $($avant.Name)" -f $e }
            }
        }
    }
}
$rapport | Set-Content (Join-Path $sortie 'rapport.txt') -Encoding UTF8
$rapport
