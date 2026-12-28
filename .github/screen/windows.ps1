# Uses Sung on the screen of a Windows computer as somebody would who starts it for the first time,
# and keeps pictures and a film of it. windows.ps1 Sung.exe FOLDER_FOR_PICTURES
param([string]$Program, [string]$Out)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, System.Windows.Forms, System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Hand {
  [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint what, int x, int y, int d, UIntPtr e);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
}
'@
[void][Hand]::SetProcessDPIAware()
$Program = (Resolve-Path $Program).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$Songs = Join-Path $HOME 'Music\Test'
$script:Failed = 0

function Fail($why) { Write-Host "FAILED: $why"; $script:Failed = 1 }

function See($name, $wait = 1.5) {
  Start-Sleep -Seconds $wait
  $screen = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
  $picture = New-Object System.Drawing.Bitmap $screen.Width, $screen.Height
  $pen = [System.Drawing.Graphics]::FromImage($picture)
  $pen.CopyFromScreen($screen.Location, [System.Drawing.Point]::Empty, $screen.Size)
  $picture.Save("$Out\$name.png")
  $pen.Dispose(); $picture.Dispose()
}

function Windows-Of-Sung {
  $ours = @(Get-Process Sung -ErrorAction SilentlyContinue | ForEach-Object Id)
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  $all = $root.FindAll('Children', [System.Windows.Automation.Condition]::TrueCondition)
  $all | Where-Object { $ours -contains $_.Current.ProcessId }
}

# The sign in the tray, which may be behind the arrow beside it.
function Sign-Of-Sung {
  $root = [System.Windows.Automation.AutomationElement]::RootElement
  foreach ($try in 1..20) {
    foreach ($class in 'Shell_TrayWnd', 'TopLevelWindowForOverflowXamlIsland', 'NotifyIconOverflowWindow') {
      $in = New-Object System.Windows.Automation.PropertyCondition(
        [System.Windows.Automation.AutomationElement]::ClassNameProperty, $class)
      foreach ($window in $root.FindAll('Children', $in)) {
        $all = $window.FindAll('Descendants', [System.Windows.Automation.Condition]::TrueCondition)
        $named = @($all | Where-Object { $_.Current.Name -match '^Sung\s' -and $_.Current.ClassName -notmatch 'TaskList' })
        if ($named) { return $named[0] }
        $arrow = @($all | Where-Object { $_.Current.Name -match 'hidden icons' })
        if ($arrow -and $try % 5 -eq 1) { Click $arrow[0] }
      }
    }
    Start-Sleep -Milliseconds 400
  }
}

function Click($one, $down = 2, $up = 4) {
  $at = $one.Current.BoundingRectangle
  [void][Hand]::SetCursorPos($at.X + $at.Width / 2, $at.Y + $at.Height / 2)
  Start-Sleep -Milliseconds 80
  [Hand]::mouse_event($down, 0, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 60
  [Hand]::mouse_event($up, 0, 0, 0, [UIntPtr]::Zero)
}

# Presses what has this name for screen readers.
function Press($name) {
  $named = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::NameProperty, $name)
  # A row says more after its title.
  $rows = New-Object System.Windows.Automation.PropertyCondition(
    [System.Windows.Automation.AutomationElement]::ControlTypeProperty,
    [System.Windows.Automation.ControlType]::ListItem)
  foreach ($try in 1..40) {
    foreach ($window in Windows-Of-Sung) {
      $one = $window.FindFirst('Descendants', $named)
      if (-not $one) {
        $one = $window.FindAll('Descendants', $rows) |
          Where-Object { $_.Current.Name.StartsWith("$name, ") } | Select-Object -First 1
      }
      if ($one -and -not $one.Current.BoundingRectangle.IsEmpty) {
        Click $one
        return
      }
    }
    Start-Sleep -Milliseconds 250
  }
  Fail "nothing is called $name"
}

function Keys($keys) { [System.Windows.Forms.SendKeys]::SendWait($keys) }

# Runs it for an answer on the command line.
function Sung {
  $answer = [System.IO.Path]::GetTempFileName()
  $asked = Start-Process $Program -ArgumentList $args -RedirectStandardOutput $answer -PassThru
  # Without this it forgets how it ended.
  [void]$asked.Handle
  if (-not $asked.WaitForExit(15000)) { $asked.Kill(); Fail "$args does not end" }
  elseif ($asked.ExitCode -ne 0) { Fail "$args ended with $($asked.ExitCode)" }
  [System.IO.File]::ReadAllText($answer)
}

function Expect($what, $words) {
  foreach ($try in 1..20) {
    $told = Sung --status
    if ($told.Contains($words)) { Write-Host "ok: $what"; return }
    Start-Sleep -Milliseconds 500
  }
  Fail "${what}: no $words in $told"
}

function Weigh($name) {
  Get-Process Sung | Select-Object Id, WorkingSet64, PrivateMemorySize64, CPU, HandleCount |
    Format-List | Out-String | Tee-Object "$Out\$name.txt"
  # There is no graphics card here, and Sung draws by itself then. What Windows has for that would
  # be slower, and ends a program now and then.
  $parts = @((Get-Process Sung).Modules.ModuleName)
  Write-Host "draws with: $($parts -match '^(d3d|dxgi|dcomp|vulkan)')"
  if ($parts -contains 'd3d10warp.dll') { Fail 'it does not draw by itself' }
}

& 'C:\Program Files\Git\bin\bash.exe' "$PSScriptRoot/songs.sh" ($Songs -replace '\\', '/')
Get-CimInstance Win32_VideoController | Format-List Name, DriverVersion, CurrentHorizontalResolution |
  Out-String | Set-Content "$Out\machine.txt"
Get-CimInstance Win32_SoundDevice | Format-List Name, Status | Out-String | Add-Content "$Out\machine.txt"
$film = Start-Process ffmpeg -PassThru -WindowStyle Hidden -ArgumentList `
  "-loglevel error -f gdigrab -framerate 15 -t 100 -i desktop -c:v libx264 -pix_fmt yuv420p -vf crop=trunc(iw/2)*2:trunc(ih/2)*2 `"$Out\film.mp4`""

# As typed into a terminal, which takes the outer quotes away. It goes with the player that begins
# next, and the music does not.
$terminal = Start-Process cmd -PassThru -ArgumentList "/k `"`"$Program`" --version & `"$Program`" --status & `"$Program`" --next`""
See 00-terminal 4
& taskkill /PID $terminal.Id /T /F | Out-Null

Start-Process $Program -RedirectStandardError "$Out\stderr.txt"
See 01-first-start 6
Press 'Add music folders'
Press 'Add folder'
Start-Sleep 3
Keys ($Songs -replace '([+^%~(){}\[\]])', '{$1}')
See 02-folder-dialog
# The first one goes into the folder, and the second one takes it.
Keys '{ENTER}'
Start-Sleep 2
Keys '{ENTER}'
See 03-folder-added 3
Press 'Done'
Start-Sleep 1
Press 'Next'
See 04-looks
Press 'Next'
Start-Sleep 1
Press 'Done'
See 05-home 3
Keys '^3'
See 06-library
Press 'This computer'
Start-Sleep 1
Press 'Songs'
Start-Sleep 1
Press 'First Light'
Expect 'a song plays' '"First Light"'
See 07-plays 3
Keys '^{RIGHT}'
Expect 'the next one plays' '"Headlights"'
Keys '{F11}'
See 08-now-playing 3
Keys '{F11}'
Keys '^l'
See 09-queue
Keys '^m'
See 10-mini 3
Keys '^m'
Start-Sleep 2
# The queue would take the place of the list of settings.
Keys '^l'
Keys '^,'
See 11-settings 2
[void](Sung --play-pause)
Expect 'it pauses from outside' '"paused"'
[void](Sung --play-pause)
Expect 'and plays on' '"playing"'
Weigh open
Press 'Desktop'
See 12-desktop
Press 'Keep playing when the window is closed'
Start-Sleep 1
Keys '%{F4}'
See 13-closed 3
Expect 'it plays on without a window' '"playing"'
Weigh closed
$sign = Sign-Of-Sung
if ($sign) {
  Click $sign 8 16
  See 13-tray-menu
  Keys '{ESC}'
  Click (Sign-Of-Sung)
  See 13-back-from-tray 3
  if (-not (Windows-Of-Sung)) { Fail 'the tray does not bring the window back' }
  Keys '%{F4}'
  Start-Sleep 2
} else { See 13-tray; Fail 'there is no sign in the tray' }
Start-Process $Program
See 14-back 3
Keys '%{F4}'
Start-Sleep 2
[void](Sung --quit)
if (Get-Process Sung -ErrorAction SilentlyContinue) { Fail 'it does not end without a window' }
Start-Process $Program
Start-Sleep 5
Keys '^q'
Start-Sleep 3
if (Get-Process Sung -ErrorAction SilentlyContinue) { Fail 'it does not quit' }
Start-Process $Program
See 15-again 5
Expect 'the queue is kept' '"Headlights"'
Weigh again
Keys '^{ESC}'
Start-Sleep 2
Keys 'Sung'
See 16-start-menu 15
Keys '{ESC}'
Start-Sleep 1
Get-Process Sung | ForEach-Object { [void]$_.CloseMainWindow() }
Start-Sleep 3
if (Get-Process Sung -ErrorAction SilentlyContinue) { Fail 'it does not close' }
$film.WaitForExit()
Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error' } `
  -ErrorAction SilentlyContinue | Where-Object Message -Match 'Sung' |
  ForEach-Object { Fail $_.Message }
exit $script:Failed
