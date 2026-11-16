# Avvio misurato da fuori, uguale per qualsiasi interfaccia (Tauri, prototipo Slint con ogni
# disegnatore): dal lancio del processo a quando la finestra esiste e a quando sullo schermo, a metà
# altezza della finestra, compaiono le cifre bianche del tempo. Non si fida di ciò che l'app dice di
# sé. Su una COPIA dei dati; la finestra deve restare in primo piano e visibile (non usare il PC).
#   powershell -NoProfile -ExecutionPolicy Bypass -File tools\misure\misura_schermo.ps1 -Exe <exe> -Dati <cartella> [-Runs 6] [-Backend winit-software]
param([Parameter(Mandatory = $true)][string]$Exe, [Parameter(Mandatory = $true)][string]$Dati, [int]$Runs = 6, [string]$Backend = "")
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing @"
using System;
using System.Diagnostics;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
public static class PrimaImmagine {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    // pixel quasi bianchi su una striscia orizzontale a metà finestra (le cifre del tempo)
    static int Chiari(RECT r) {
        int w = (r.Right - r.Left) / 2, x0 = r.Left + (r.Right - r.Left) / 4, y = (r.Top + r.Bottom) / 2;
        if (w <= 0) return 0;
        using (var bmp = new Bitmap(w, 3)) {
            using (var g = Graphics.FromImage(bmp)) g.CopyFromScreen(x0, y - 1, 0, 0, new Size(w, 3));
            int n = 0;
            for (int x = 0; x < w; x++) for (int k = 0; k < 3; k++) { var c = bmp.GetPixel(x, k); if (c.R > 215 && c.G > 215 && c.B > 215) n++; }
            return n;
        }
    }
    public static string Misura(string exe, int limite) {
        var sw = Stopwatch.StartNew();
        var p = Process.Start(new ProcessStartInfo(exe) { UseShellExecute = false });
        long finestra = -1, contenuto = -1;
        while (sw.ElapsedMilliseconds < limite) {
            p.Refresh();
            var h = p.MainWindowHandle;
            if (h != IntPtr.Zero) {
                if (finestra < 0) finestra = sw.ElapsedMilliseconds;
                RECT r;
                if (GetWindowRect(h, out r) && Chiari(r) > 12) { contenuto = sw.ElapsedMilliseconds; break; }
            }
            Thread.Sleep(1);
        }
        try { p.Kill(); } catch { }
        return finestra + " " + contenuto;
    }
}
"@
[PrimaImmagine]::SetProcessDPIAware() | Out-Null
$s = Join-Path $env:TEMP "lookahead-misure"
New-Item -ItemType Directory -Force $s | Out-Null
$env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $s "webview"
Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS, Env:LOOKAHEAD_AVVIO -ErrorAction SilentlyContinue
$env:LOOKAHEAD_LEGACY_DIR = Join-Path $s "nessuna-app-python"
if ($Backend) { $env:SLINT_BACKEND = $Backend } else { Remove-Item Env:SLINT_BACKEND -ErrorAction SilentlyContinue }
$copy = Join-Path $s "dati-schermo"
if (Test-Path $copy) { Remove-Item -Recurse -Force $copy }
Copy-Item -Recurse $Dati $copy
$env:LOOKAHEAD_DATA_DIR = $copy
$f = @(); $c = @()
for ($r = 1; $r -le $Runs; $r++) {
    $out = [PrimaImmagine]::Misura($Exe, 8000) -split " "
    Write-Output ("giro{0}  finestra {1,5}  cifre {2,5}" -f $r, $out[0], $out[1])
    if ($r -gt 1) { $f += [int]$out[0]; $c += [int]$out[1] }
    Start-Sleep -Milliseconds 1500
}
$f = $f | Sort-Object; $c = $c | Sort-Object
Write-Output ("mediana finestra {0,5}  cifre {1,5}   (giri dal secondo)" -f $f[[int][Math]::Floor(($f.Count - 1) / 2)], $c[[int][Math]::Floor(($c.Count - 1) / 2)])
