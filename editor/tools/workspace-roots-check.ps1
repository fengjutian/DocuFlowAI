# The window-level check of the roots of a workspace: a folder can be added to
# a workspace that is open, and a folder can be taken out of it.
#
# The project is a folder of its own, outside the workspace, so the check does
# not touch the code of the editor.
#
# What the check proves, in the window and not in a unit test:
#
# 1. The command that adds a folder asks for a path: the box is drawn over the
#    body of the document.
# 2. Writing a path and pressing enter adds the folder: the file panel has a
#    row for it.
# 3. The workspace file on disk has the folder in it: the folders of a
#    workspace are really written down.
# 4. The command that takes a folder out lists the roots of the workspace: the
#    list is drawn over the body of the document.
# 5. Taking a folder out removes its row from the file panel.
# 6. The workspace file on disk does not have the folder any more.
#
# The script is written without a byte order mark on purpose: it has no
# Chinese in it, and a script with Chinese in it has to have one, or Windows
# PowerShell reads it as something else.

$ErrorActionPreference = 'Stop'

$root = Split-Path -Parent $PSScriptRoot
$exe = Join-Path $root 'target\debug\codeweaver-editor.exe'
$logs = Join-Path $root '.dev-logs'
$run = Join-Path $env:LOCALAPPDATA 'CodeWeaver\check'
$project = Join-Path $run 'roots-project'
$workspaceFile = Join-Path $project 'proj.code-workspace'
$shotAdded = Join-Path $logs 'roots-added.png'
$shotPicking = Join-Path $logs 'roots-picking.png'
$shotRemoved = Join-Path $logs 'roots-removed.png'
$report = Join-Path $logs 'roots-check.json'

$sig = @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public class Win32 {
  [DllImport("user32.dll")] public static extern bool EnumWindows(EnumProc callback, IntPtr extra);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);
  [DllImport("user32.dll", EntryPoint = "GetWindowThreadProcessId")] public static extern uint ThreadOfWindow(IntPtr h, IntPtr pid);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowText(IntPtr h, StringBuilder text, int max);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int command);
  [DllImport("user32.dll")] public static extern bool GetCursorPos(out POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int dx, int dy, uint data, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool SetProcessDpiAwarenessContext(IntPtr value);
  [DllImport("user32.dll")] public static extern IntPtr GetThreadDpiAwarenessContext();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool BringWindowToTop(IntPtr h);
  [DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
  [DllImport("user32.dll")] public static extern bool AttachThreadInput(uint from, uint to, bool attach);
  [DllImport("kernel32.dll")] public static extern uint GetCurrentThreadId();

  public delegate bool EnumProc(IntPtr h, IntPtr extra);
  public struct RECT { public int Left, Top, Right, Bottom; }
  public struct POINT { public int X, Y; }

  public static IntPtr Find(uint wanted) {
    IntPtr found = IntPtr.Zero;
    EnumWindows(delegate(IntPtr h, IntPtr extra) {
      uint pid;
      GetWindowThreadProcessId(h, out pid);
      if (pid != wanted) return true;
      if (!IsWindowVisible(h)) return true;
      var text = new StringBuilder(256);
      GetWindowText(h, text, 256);
      if (text.ToString() != "CodeWeaver") return true;
      RECT r;
      if (!GetClientRect(h, out r) || r.Right <= 0 || r.Bottom <= 0) return true;
      found = h;
      return false;
    }, IntPtr.Zero);
    return found;
  }
}
'@
Add-Type -TypeDefinition $sig
Add-Type -AssemblyName System.Drawing

[Win32]::SetProcessDpiAwarenessContext([IntPtr](-4)) | Out-Null
$awareness = [Win32]::GetThreadDpiAwarenessContext()
$scriptIsAware = ($awareness -eq [IntPtr](-4)) -or ($awareness -eq [IntPtr](-3))
Write-Output "the script is scale aware: $scriptIsAware"

$TOPMOST = [IntPtr](-1)
$SWP_SHOWWINDOW = 0x0040

# The places of the parts of the window, in the pixels of the window.
$ACTIVITY_BAR = 48.0
$SIDEBAR = 220.0

# The panel of the file panel: the title of the section, and then the rows.
$SECTION_TITLE = 28.0
$ROW = 22.0
# How much a level of the tree is indented, and the room the mark of a row
# takes before the name.
$INDENT = 14.0
$MARK = 15.0

# The box that asks for the path of a folder sits in the top left corner of
# the body of the document, the way the box that asks for a name does.
$TEXT_X = $ACTIVITY_BAR + $SIDEBAR + 16.0 + 56.0
$TEXT_Y = 34.0 + 24.0
$BOX_X = $TEXT_X + 8.0
$BOX_Y = $TEXT_Y + 8.0
$BOX_WIDTH = 380.0
$BOX_HEIGHT = 40.0

# The virtual keys the check presses.
$VK_CONTROL = 0x11
$VK_SHIFT = 0x10
$VK_A = 0x41
$VK_R = 0x52
$VK_RETURN = 0x0D
$VK_ESCAPE = 0x1B
$VK_BACKSPACE = 0x08

if (-not (Test-Path $exe)) {
    throw "the editor is not built; run 'cargo build -p codeweaver-editor' first"
}

# The check drives the editor that is on disk, so that one has to be the one
# the sources describe.
$editorCrates = @('app', 'platform', 'render', 'text', 'syntax', 'lsp', 'dap', 'ui', 'workspace', 'workbench', 'editor-core', 'agent-acp', 'agent-ui', 'diff')
$newest = $editorCrates | ForEach-Object {
    $crate = Join-Path $root "crates\$_"
    if (Test-Path $crate) {
        Get-ChildItem -Path (Join-Path $crate 'src') -Recurse -Include *.rs -ErrorAction SilentlyContinue
    }
} | Sort-Object LastWriteTime -Descending | Select-Object -First 1
if ($newest -and (Get-Item $exe).LastWriteTime -lt $newest.LastWriteTime) {
    throw "the editor is older than its sources; run 'cargo build -p codeweaver-editor' first"
}

# The editor runs from a folder of its own, outside the workspace.
New-Item -ItemType Directory -Force -Path $run | Out-Null
$runExe = Join-Path $run 'codeweaver-editor.exe'
Copy-Item $exe $runExe -Force
Write-Output "the editor runs from $runExe"

New-Item -ItemType Directory -Force -Path $logs | Out-Null

# The settings of the user.
#
# The editor reads them from APPDATA, and the check points that at a folder of
# its own: the size of the text has to be the one the check decides, and not
# the one of the person who runs the check.
$appData = Join-Path $run 'appdata'
$env:APPDATA = $appData
New-Item -ItemType Directory -Force -Path (Join-Path $appData 'CodeWeaver') | Out-Null
[System.IO.File]::WriteAllText(
    (Join-Path $appData 'CodeWeaver\settings.json'),
    "{ `"fontSize`": 100 }`n",
    (New-Object System.Text.UTF8Encoding($false)))
Write-Output "the settings of the user: $(Join-Path $appData 'CodeWeaver\settings.json')"

# The files of the check: two folders, a file in each of them, a third folder
# that is not in the workspace yet, and the workspace file that names the two.
if (Test-Path $project) { Remove-Item -Recurse -Force $project }
New-Item -ItemType Directory -Force -Path (Join-Path $project 'alpha') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $project 'beta') | Out-Null
New-Item -ItemType Directory -Force -Path (Join-Path $project 'gamma') | Out-Null
[System.IO.File]::WriteAllText(
    (Join-Path $project 'alpha\one.txt'),
    "one`n",
    (New-Object System.Text.UTF8Encoding($false)))
[System.IO.File]::WriteAllText(
    (Join-Path $project 'beta\two.txt'),
    "two`n",
    (New-Object System.Text.UTF8Encoding($false)))
[System.IO.File]::WriteAllText(
    (Join-Path $project 'gamma\three.txt'),
    "three`n",
    (New-Object System.Text.UTF8Encoding($false)))
[System.IO.File]::WriteAllText(
    $workspaceFile,
    "{`n  `"folders`": [`n    { `"path`": `"alpha`" },`n    { `"path`": `"beta`" }`n  ]`n}`n",
    (New-Object System.Text.UTF8Encoding($false)))
Write-Output "the workspace file: $workspaceFile"

$script:Factor = 1.0
$script:Scale = 1.0

# The scale of the window: the editor draws in the pixels of the screen, and
# its own places are given in the pixels of the window.
function To-Screen([double]$logical) {
    return [int]($logical * $script:Scale)
}

# The pixels of the screen, when the script is not aware of the scale.
function To-Physical([double]$value) {
    if ($scriptIsAware) { return $value }
    return $value * $script:Factor
}

# Presses a key with modifiers.
function Send-Chord([int[]]$modifiers, [int]$virtualKey) {
    $sequence = @()
    foreach ($modifier in $modifiers) {
        $sequence += ,@($modifier, $false)
    }
    $sequence += ,@($virtualKey, $false)
    $sequence += ,@($virtualKey, $true)
    for ($i = $modifiers.Length - 1; $i -ge 0; $i--) {
        $sequence += ,@($modifiers[$i], $true)
    }
    foreach ($step in $sequence) {
        $flags = if ($step[1]) { 2 } else { 0 }
        [Win32]::keybd_event([byte]$step[0], 0, [uint32]$flags, [UIntPtr]::Zero)
        Start-Sleep -Milliseconds 60
    }
}

# Presses a key that has no modifier.
function Send-Key([int]$virtualKey) {
    [Win32]::keybd_event([byte]$virtualKey, 0, [uint32]0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
    [Win32]::keybd_event([byte]$virtualKey, 0, [uint32]2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 60
}

# Writes a name, one key at a time.
function Send-Text([string]$text) {
    foreach ($letter in $text.ToCharArray()) {
        $code = [int][char]::ToUpperInvariant($letter)
        Send-Key $code
    }
}

function Save-Window([IntPtr]$handle, [string]$path) {
    $client = New-Object Win32+RECT
    for ($attempt = 0; $attempt -lt 5; $attempt++) {
        [Win32]::ShowWindow($handle, 9) | Out-Null
        [Win32]::SetWindowPos($handle, $TOPMOST, 40, 40, 1201, 751, $SWP_SHOWWINDOW) | Out-Null
        Start-Sleep -Seconds 2
        [Win32]::GetClientRect($handle, [ref]$client) | Out-Null
        if ($client.Right -gt 0 -and $client.Bottom -gt 0) { break }
        Write-Host "the window has no client area (attempt $($attempt + 1)), restoring it again"
    }
    if ($client.Right -le 0 -or $client.Bottom -le 0) {
        throw 'the editor window has no client area to capture'
    }

    $window = New-Object Win32+RECT
    [Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
    $origin = New-Object Win32+POINT
    [Win32]::ClientToScreen($handle, [ref]$origin) | Out-Null

    $width = [int](To-Physical ($window.Right - $window.Left))
    $height = [int](To-Physical ($window.Bottom - $window.Top))
    $bitmap = New-Object System.Drawing.Bitmap $width, $height
    $graphics = [System.Drawing.Graphics]::FromImage($bitmap)
    $hdc = $graphics.GetHdc()
    $ok = [Win32]::PrintWindow($handle, $hdc, 2)
    $graphics.ReleaseHdc($hdc)
    $bitmap.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $graphics.Dispose()
    return @{
        Bitmap = $bitmap
        Ok = $ok
        Left = $origin.X - $window.Left
        Top = $origin.Y - $window.Top
        ScreenLeft = $origin.X
        ScreenTop = $origin.Y
        Width = [int](To-Physical $client.Right)
        Height = [int](To-Physical $client.Bottom)
    }
}

# The number of pixels that are different in two pictures, in one area.
function Count-Difference($first, $second, [int]$left, [int]$top, [int]$width, [int]$height) {
    $count = 0
    $maxX = [Math]::Min($first.Width, $second.Width)
    $maxY = [Math]::Min($first.Height, $second.Height)
    for ($y = $top; $y -lt $top + $height; $y++) {
        if ($y -lt 0 -or $y -ge $maxY) { continue }
        for ($x = $left; $x -lt $left + $width; $x++) {
            if ($x -lt 0 -or $x -ge $maxX) { continue }
            $a = $first.GetPixel($x, $y)
            $b = $second.GetPixel($x, $y)
            if ($a.R -ne $b.R -or $a.G -ne $b.G -or $a.B -ne $b.B) { $count++ }
        }
    }
    return $count
}

# The ground the text is drawn on: the most common colour of the area.
function Get-Ground($picture, [int]$left, [int]$top, [int]$width, [int]$height) {
    $counts = @{}
    for ($y = $top; $y -lt $top + $height; $y += 2) {
        for ($x = $left; $x -lt $left + $width; $x += 2) {
            $pixel = $picture.GetPixel($x, $y)
            $key = "$($pixel.R),$($pixel.G),$($pixel.B)"
            if ($counts.ContainsKey($key)) { $counts[$key] += 1 } else { $counts[$key] = 1 }
        }
    }
    $best = $null
    $most = 0
    foreach ($key in $counts.Keys) {
        if ($counts[$key] -gt $most) { $most = $counts[$key]; $best = $key }
    }
    if (-not $best) { return @(0, 0, 0) }
    $parts = $best.Split(',')
    return @([int]$parts[0], [int]$parts[1], [int]$parts[2])
}

# The pixels of an area that are not the ground of the area: the ink of the
# text, of the numbers and of the tabs.
function Count-Ink($picture, [int]$left, [int]$top, [int]$width, [int]$height) {
    $ground = Get-Ground $picture $left $top $width $height
    $count = 0
    for ($y = $top; $y -lt $top + $height; $y++) {
        if ($y -lt 0 -or $y -ge $picture.Height) { continue }
        for ($x = $left; $x -lt $left + $width; $x++) {
            if ($x -lt 0 -or $x -ge $picture.Width) { continue }
            $pixel = $picture.GetPixel($x, $y)
            if ([Math]::Abs($pixel.R - $ground[0]) -gt 6 -or
                [Math]::Abs($pixel.G - $ground[1]) -gt 6 -or
                [Math]::Abs($pixel.B - $ground[2]) -gt 6) {
                $count++
            }
        }
    }
    return $count
}

# The place of an area of the window in the picture: the pixels of the window
# become the pixels of the picture.
function Region($shot, [double]$x, [double]$y, [double]$width, [double]$height) {
    return @{
        Left = [int]($shot.Left + (To-Screen $x))
        Top = [int]($shot.Top + (To-Screen $y))
        Width = [int](To-Screen $width)
        Height = [int](To-Screen $height)
    }
}

function Start-Editor([string[]]$arguments) {
    Get-Process -Name codeweaver-editor -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 500
    $process = Start-Process -FilePath $runExe -ArgumentList $arguments `
        -RedirectStandardOutput (Join-Path $logs 'roots-app-out.log') `
        -RedirectStandardError (Join-Path $logs 'roots-app-err.log') -PassThru
    $handle = [IntPtr]::Zero
    for ($i = 0; $i -lt 60; $i++) {
        Start-Sleep -Milliseconds 250
        $process.Refresh()
        if (-not $process.HasExited) {
            $handle = [Win32]::Find([uint32]$process.Id)
            if ($handle -ne [IntPtr]::Zero) { break }
        }
    }
    if ($handle -eq [IntPtr]::Zero) { throw 'the editor window never appeared' }
    Start-Sleep -Seconds 3
    $script:Factor = [Win32]::GetDpiForWindow($handle) / 96.0
    $script:Scale = $script:Factor
    [Win32]::SetWindowPos($handle, $TOPMOST, 40, 40, 1200, 750, $SWP_SHOWWINDOW) | Out-Null
    Start-Sleep -Seconds 2

    # The real cursor must not be over the editor: its own messages arrive
    # after the posted ones, and the editor would follow the real cursor
    # instead of the message.
    $window = New-Object Win32+RECT
    [Win32]::GetWindowRect($handle, [ref]$window) | Out-Null
    $where = New-Object Win32+POINT
    for ($attempt = 0; $attempt -lt 5; $attempt++) {
        [Win32]::SetCursorPos(10, 10) | Out-Null
        Start-Sleep -Milliseconds 300
        [Win32]::GetCursorPos([ref]$where) | Out-Null
        if ($where.X -ge $window.Left -and $where.X -lt $window.Right -and
            $where.Y -ge $window.Top -and $where.Y -lt $window.Bottom) {
            Write-Host "the cursor is still over the editor window ($($where.X),$($where.Y)), moving it again"
            continue
        }
        break
    }
    return @{ Process = $process; Handle = $handle }
}

# Gives the editor the keyboard focus.
function Focus-Editor([IntPtr]$handle) {
    $foreground = [Win32]::GetForegroundWindow()
    $other = [Win32]::ThreadOfWindow($foreground, [IntPtr]::Zero)
    $mine = [Win32]::GetCurrentThreadId()
    [Win32]::AttachThreadInput($mine, $other, $true) | Out-Null
    [Win32]::BringWindowToTop($handle) | Out-Null
    [Win32]::SetForegroundWindow($handle) | Out-Null
    [Win32]::AttachThreadInput($mine, $other, $false) | Out-Null
    Start-Sleep -Milliseconds 400
    $now = [Win32]::GetForegroundWindow()
    Write-Host "the editor has the focus: $($now -eq $handle)"
}

$script:checks = @()
function Check([string]$name, [bool]$ok, [string]$detail) {
    $script:checks += @{ name = $name; ok = $ok; detail = $detail }
    Write-Host ("{0}: {1} ({2})" -f $name, $(if ($ok) { 'passed' } else { 'FAILED' }), $detail)
}

try {
    $cursor = New-Object Win32+POINT
    [Win32]::GetCursorPos([ref]$cursor) | Out-Null
    [Win32]::SetCursorPos(10, 10) | Out-Null
    Start-Sleep -Milliseconds 300

    # The places of the rows of the file panel.
    #
    # The first row is the first folder of the workspace, the second row is
    # the file under it, the third row is the second folder and the fourth row
    # is the file under that one. The fifth row is the folder that is added by
    # the check, and the sixth row is the file under it.
    $panelLeft = $ACTIVITY_BAR
    $nameOfFolder = $panelLeft + 8.0 + $MARK
    $nameOfFile = $panelLeft + 8.0 + $INDENT + $MARK
    $firstFolder = $SECTION_TITLE
    $firstFile = $SECTION_TITLE + $ROW
    $secondFolder = $SECTION_TITLE + $ROW * 2
    $secondFile = $SECTION_TITLE + $ROW * 3
    $thirdFolder = $SECTION_TITLE + $ROW * 4
    $thirdFile = $SECTION_TITLE + $ROW * 5

    $editor = Start-Editor @($workspaceFile)
    $handle = $editor.Handle
    try {
        Write-Host "editor window: $handle, scale $($script:Factor)"
        Focus-Editor $handle

        $before = Save-Window $handle $shotAdded
        Write-Host "saved $shotAdded"
        $width = [int]($before.Width / $script:Factor)
        $height = [int]($before.Height / $script:Factor)

        # The name of the second folder of the workspace, before anything is
        # changed: the row of it is there.
        $folderTwo = Region $before $nameOfFolder ($secondFolder + 2) 120 18
        $inkFolderTwo = Count-Ink $before.Bitmap $folderTwo.Left $folderTwo.Top $folderTwo.Width $folderTwo.Height
        Write-Host "the second folder of the workspace: $inkFolderTwo pixels of ink"

        # The command that adds a folder: Ctrl+Shift+A. It asks for the path
        # of the folder in a box over the body of the document.
        Send-Chord @($VK_CONTROL, $VK_SHIFT) $VK_A
        Start-Sleep -Seconds 2
        Focus-Editor $handle
        $asking = Save-Window $handle $shotPicking
        Write-Host "saved $shotPicking"
        $box = Region $asking $BOX_X $BOX_Y $BOX_WIDTH $BOX_HEIGHT
        $inkBox = Count-Ink $asking.Bitmap $box.Left $box.Top $box.Width $box.Height
        Write-Host "the box that asks for the path: $inkBox pixels of ink"

        Check 'the command that adds a folder asks for a path' `
            ($inkBox -gt 5) `
            "$inkBox pixels of ink in the box over the body of the document"

        # The path of the folder is written and the enter key is pressed: the
        # folder is added to the workspace.
        Send-Text 'gamma'
        Start-Sleep -Milliseconds 500
        Send-Key $VK_RETURN
        Start-Sleep -Seconds 2
        Focus-Editor $handle

        $added = Save-Window $handle $shotAdded
        Write-Host "saved $shotAdded"
        $folderThree = Region $added $nameOfFolder ($thirdFolder + 2) 120 18
        $fileThree = Region $added $nameOfFile ($thirdFile + 2) 120 18
        $inkFolderThree = Count-Ink $added.Bitmap $folderThree.Left $folderThree.Top $folderThree.Width $folderThree.Height
        $inkFileThree = Count-Ink $added.Bitmap $fileThree.Left $fileThree.Top $fileThree.Width $fileThree.Height
        Write-Host "the folder that was added: $inkFolderThree pixels of ink, the file under it: $inkFileThree"

        Check 'the folder that was added has a row in the file panel' `
            ($inkFolderThree -gt 5) `
            "$inkFolderThree pixels of ink in the name of the added folder"

        Check 'the files of the added folder are below its row' `
            ($inkFileThree -gt 5) `
            "$inkFileThree pixels of ink in the file under the added folder"

        # The workspace file on disk has the folder in it: the folders of a
        # workspace are really written down.
        $written = [System.IO.File]::ReadAllText($workspaceFile)
        Write-Host "the workspace file after the folder was added:"
        Write-Host $written
        Check 'the workspace file has the folder that was added' `
            ($written -match 'gamma') `
            'the file on disk names the folder that was added'

        # The command that takes a folder out: Ctrl+Shift+R. It lists the
        # roots of the workspace in a box over the body of the document.
        Send-Chord @($VK_CONTROL, $VK_SHIFT) $VK_R
        Start-Sleep -Seconds 2
        Focus-Editor $handle
        $picking = Save-Window $handle $shotPicking
        Write-Host "saved $shotPicking"
        $list = Region $picking $BOX_X $BOX_Y $BOX_WIDTH ($BOX_HEIGHT + $ROW * 3)
        $inkList = Count-Ink $picking.Bitmap $list.Left $list.Top $list.Width $list.Height
        Write-Host "the list of the roots of the workspace: $inkList pixels of ink"

        Check 'the command that takes a folder out lists the roots' `
            ($inkList -gt 5) `
            "$inkList pixels of ink in the list of the roots over the body of the document"

        # The first root is picked and the enter key is pressed: the folder is
        # taken out of the workspace.
        Send-Key $VK_RETURN
        Start-Sleep -Seconds 2
        Focus-Editor $handle

        $removed = Save-Window $handle $shotRemoved
        Write-Host "saved $shotRemoved"
        $folderOneAfter = Region $removed $nameOfFolder ($firstFolder + 2) 120 18
        $fileOneAfter = Region $removed $nameOfFile ($firstFile + 2) 120 18
        $inkFileOneAfter = Count-Ink $removed.Bitmap $fileOneAfter.Left $fileOneAfter.Top $fileOneAfter.Width $fileOneAfter.Height
        Write-Host "the file under the first folder after it was taken out: $inkFileOneAfter pixels of ink"

        Check 'the folder that was taken out is gone from the file panel' `
            ($inkFileOneAfter -lt 5) `
            "$inkFileOneAfter pixels of ink in the file under the first folder, the row of the folder is gone"

        # The workspace file on disk does not have the folder any more.
        $written = [System.IO.File]::ReadAllText($workspaceFile)
        Write-Host "the workspace file after the folder was taken out:"
        Write-Host $written
        Check 'the workspace file does not have the folder that was taken out' `
            (-not ($written -match '"alpha"')) `
            'the file on disk does not name the folder that was taken out'

        $passed = @($script:checks | Where-Object { $_.ok }).Count
        $failed = @($script:checks | Where-Object { -not $_.ok }).Count
        @{ checks = $script:checks; passed = $passed; failed = $failed } |
            ConvertTo-Json -Depth 4 | Set-Content -Path $report -Encoding UTF8
        Write-Host "the report is in $report"
        Write-Host "passed: $passed, failed: $failed"
        if ($failed -gt 0) { exit 1 }
    }
    finally {
        Get-Process -Name codeweaver-editor -ErrorAction SilentlyContinue | Stop-Process -Force
    }
}
catch {
    Write-Host "the check failed: $_"
    exit 1
}
