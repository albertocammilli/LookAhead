# Schermata della finestra del prototipo (non ha la porta di debug della WebView): avvia l'eseguibile,
# aspetta, cattura il rettangolo della finestra dallo schermo. La finestra deve essere visibile.
# Vale anche per l'app nativa (`-Titolo "Look Ahead"`).
#   powershell -NoProfile -ExecutionPolicy Bypass -File prototipo-slint\foto.ps1 -Exe <exe> -Png <file> [-Attesa 2500] [-Titolo <titolo>]
param([Parameter(Mandatory = $true)][string]$Exe, [Parameter(Mandatory = $true)][string]$Png, [int]$Attesa = 2500, [switch]$Lascia, [string]$Titolo = "Look Ahead (prototipo Slint)")
Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public static class Finestre {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
}
"@
[Finestre]::SetProcessDPIAware() | Out-Null
$p = Start-Process -FilePath $Exe -PassThru
Start-Sleep -Milliseconds $Attesa
# [NullString]: con $null PowerShell passerebbe una stringa vuota come classe, e non trova nulla
$h = [Finestre]::FindWindow([NullString]::Value, $Titolo)
if ($h -eq [IntPtr]::Zero) { Write-Output "finestra non trovata"; Stop-Process -Id $p.Id -Force; exit 1 }
[Finestre]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 300
$r = New-Object Finestre+RECT
[Finestre]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left; $hh = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap $w, $hh
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
$bmp.Save($Png, [System.Drawing.Imaging.ImageFormat]::Png)
Write-Output "schermata ${w}x${hh} in $Png"
if (-not $Lascia) { Stop-Process -Id $p.Id -Force }
