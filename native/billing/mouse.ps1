# Clicks with the real mouse at a point inside a window, for smoke.mjs.
# mouse.ps1 <window title> <x> <y> <times>   (physical pixels from the top left of the page)
param([string]$Title, [int]$X, [int]$Y, [int]$Times = 1)
$ErrorActionPreference = "Stop"
Add-Type -TypeDefinition @"
using System; using System.Runtime.InteropServices;
public static class Mouse {
  public struct P { public int X, Y; }
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(IntPtr c, string t);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref P p);
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr a, int x, int y, int w, int t, uint f);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);
}
"@
[void][Mouse]::SetProcessDPIAware()
$h = [Mouse]::FindWindowW([IntPtr]::Zero, $Title)
if ($h -eq [IntPtr]::Zero) { throw "There is no window called $Title" }
[void][Mouse]::SetWindowPos($h, [IntPtr]::new(-1), 0, 0, 0, 0, 0x13) # on top, without moving it
$p = New-Object Mouse+P; $p.X = $X; $p.Y = $Y
[void][Mouse]::ClientToScreen($h, [ref]$p)
[void][Mouse]::SetCursorPos($p.X, $p.Y)
Start-Sleep -Milliseconds 150
for ($i = 0; $i -lt $Times; $i++) {
  [Mouse]::mouse_event(2, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 90
  [Mouse]::mouse_event(4, 0, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 70
}
