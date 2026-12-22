# Starts the built portable LiteDock on a Windows runner in each theme and material, and saves pictures of
# the real window (title bar included): the editor, then the Settings page. Checks that the native title
# bar follows the theme and glass. Used by the win-shots job in .github/workflows/build.yml (manual runs
# only). Nothing here ships with the app.
param([Parameter(Mandatory)] [string] $Zip, [string] $Out = "win-shots")
$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type @"
using System; using System.Runtime.InteropServices;
public static class W {
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [DllImport("dwmapi.dll")] public static extern int DwmGetWindowAttribute(IntPtr h, int a, out RECT r, int s);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr h, int x, int y, int w, int hh, bool r);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  public static void Click(int x, int y) { SetCursorPos(x, y); mouse_event(2, 0, 0, 0, IntPtr.Zero); mouse_event(4, 0, 0, 0, IntPtr.Zero); }
}
"@
New-Item -ItemType Directory -Force $Out | Out-Null
$scr = [System.Windows.Forms.Screen]::PrimaryScreen
Write-Host "screen: $($scr.Bounds.Width) x $($scr.Bounds.Height)"

function Save-Window([IntPtr] $h, [string] $name) {
  $r = New-Object W+RECT
  [W]::DwmGetWindowAttribute($h, 9, [ref] $r, 16) | Out-Null # DWMWA_EXTENDED_FRAME_BOUNDS
  $w = [Math]::Min($r.R, $scr.Bounds.Width) - [Math]::Max($r.L, 0); $ht = [Math]::Min($r.B, $scr.Bounds.Height) - [Math]::Max($r.T, 0)
  $bmp = New-Object System.Drawing.Bitmap $w, $ht
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $g.CopyFromScreen([Math]::Max($r.L, 0), [Math]::Max($r.T, 0), 0, 0, $bmp.Size)
  $file = Join-Path $Out "$name.png"
  $bmp.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
  $g.Dispose(); $bmp.Dispose()
  Write-Host "saved $file ($w x $ht)"
  if ($env:UI_SHOTS_LOG -eq "1") {
    $b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($file)); $n = [Math]::Ceiling($b64.Length / 8000)
    for ($k = 0; $k -lt $n; $k++) { Write-Host ("@@SHOT $name {0}/{1} {2}" -f ($k + 1), $n, $b64.Substring($k * 8000, [Math]::Min(8000, $b64.Length - $k * 8000))) }
  }
  return $r
}

# Warm-up: the first WebView2 start on a fresh machine is slow and can show an empty page.
$warm = Join-Path $env:RUNNER_TEMP "ld-warm"
Expand-Archive $Zip -DestinationPath $warm -Force
$wp = Start-Process -FilePath (Join-Path $warm "LiteDock/LiteDock.exe") -PassThru
Start-Sleep -Seconds 15
Stop-Process $wp -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2

foreach ($combo in @("dark liquid", "dark frosted", "dark solid", "oled liquid", "oled frosted", "oled solid")) {
  $theme, $glass = $combo.Split(" ")
  $dir = Join-Path $env:RUNNER_TEMP "ld-$theme-$glass"
  Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
  Expand-Archive $Zip -DestinationPath $dir
  $app = Join-Path $dir "LiteDock"
  New-Item -ItemType Directory -Force "$app/data" | Out-Null
  "{`"version`":1,`"settings`":{`"theme`":`"$theme`",`"glass`":`"$glass`",`"openEditorOnStart`":true,`"showWhatsNew`":false,`"updateMode`":`"off`"}}" | Out-File -Encoding ascii "$app/data/config.json"
  $p = Start-Process -FilePath "$app/LiteDock.exe" -PassThru
  $h = [IntPtr]::Zero
  for ($i = 0; $i -lt 40 -and $h -eq [IntPtr]::Zero; $i++) { Start-Sleep -Milliseconds 500; $p.Refresh(); $h = $p.MainWindowHandle }
  if ($h -eq [IntPtr]::Zero) { Write-Host "no window for $combo"; Stop-Process $p -Force; continue }
  [W]::MoveWindow($h, 0, 0, 1080, 680, $true) | Out-Null
  [W]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Seconds 7
  $r = Save-Window $h "win-$theme-$glass"
  if ($combo -eq "dark liquid") {
    # the whole screen once: the taskbar button and the tray icon show the app icon
    $bmp = New-Object System.Drawing.Bitmap $scr.Bounds.Width, $scr.Bounds.Height
    $g = [System.Drawing.Graphics]::FromImage($bmp); $g.CopyFromScreen(0, 0, 0, 0, $bmp.Size)
    $crop = $bmp.Clone((New-Object System.Drawing.Rectangle 0, ($scr.Bounds.Height - 64), $scr.Bounds.Width, 64), $bmp.PixelFormat)
    $file = Join-Path $Out "win-taskbar.png"; $crop.Save($file, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose(); $crop.Dispose()
    if ($env:UI_SHOTS_LOG -eq "1") {
      $b64 = [Convert]::ToBase64String([IO.File]::ReadAllBytes($file)); $n = [Math]::Ceiling($b64.Length / 8000)
      for ($k = 0; $k -lt $n; $k++) { Write-Host ("@@SHOT win-taskbar {0}/{1} {2}" -f ($k + 1), $n, $b64.Substring($k * 8000, [Math]::Min(8000, $b64.Length - $k * 8000))) }
    }
  }
  # the Settings page: the gear in the slim navigation (window at its smallest size)
  [W]::Click($r.L + 38, $r.T + 415)
  Start-Sleep -Seconds 2
  Save-Window $h "win-$theme-$glass-settings" | Out-Null
  Stop-Process $p -Force
  Start-Sleep -Seconds 1
}

# Number centring inside the real app (WebView2 with Windows' own fonts), in Dark and OLED, through the
# WebView2 debugging port; only for this check, never in the shipped app.
if ($env:CENTERING -eq "1") {
  foreach ($theme in @("dark", "oled")) {
    $dir = Join-Path $env:RUNNER_TEMP "ld-ctr-$theme"
    Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
    Expand-Archive $Zip -DestinationPath $dir
    $app = Join-Path $dir "LiteDock"
    New-Item -ItemType Directory -Force "$app/data" | Out-Null
    "{`"version`":1,`"settings`":{`"theme`":`"$theme`",`"glass`":`"liquid`",`"openEditorOnStart`":true,`"showWhatsNew`":false,`"updateMode`":`"off`"}}" | Out-File -Encoding ascii "$app/data/config.json"
    # WebView2 reuses a browser process that is still running for the same data folder, and then ignores
    # new arguments: make sure none is left from the pictures above.
    Get-Process msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = "--remote-debugging-port=9222"
    $p = Start-Process -FilePath "$app/LiteDock.exe" -PassThru
    Start-Sleep -Seconds 10
    node tools/win-shots/centering-win.mjs win-shots $theme
    Stop-Process $p -Force -ErrorAction SilentlyContinue
    Get-Process msedgewebview2 -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS
    Start-Sleep -Seconds 2
  }
}
