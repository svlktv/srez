param([Parameter(Mandatory = $true)][string]$Package)
$ErrorActionPreference = 'Stop'

Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type -ReferencedAssemblies System.Windows.Forms.dll, System.Drawing.dll -TypeDefinition @'
using System;
using System.Drawing;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

public sealed class SrezFixture : Form
{
    volatile int clicks;
    int offset;
    int motion;
    System.Windows.Forms.Timer animation;
    public int Clicks { get { return clicks; } }

    protected override void OnMouseDown(MouseEventArgs e)
    {
        clicks++;
        Invalidate();
        base.OnMouseDown(e);
    }

    protected override void OnMouseWheel(MouseEventArgs e)
    {
        offset = Math.Max(0, Math.Min(770, offset - e.Delta * 3 / 4));
        Invalidate();
        base.OnMouseWheel(e);
    }

    protected override void OnPaint(PaintEventArgs e)
    {
        e.Graphics.Clear(clicks % 2 == 0 ? Color.WhiteSmoke : Color.Lavender);
        for (int i = 0; i < 72; i++)
        {
            int y = i * 27 - offset;
            if (y < -28 || y >= ClientSize.Height) continue;
            e.Graphics.DrawLine(Pens.Silver, 0, y + 24, ClientSize.Width, y + 24);
            e.Graphics.DrawString("Order " + (i * 19343 + 701), Font, Brushes.Black, 150, y + 4);
            e.Graphics.DrawString("Total " + (i * i * 167 + 977), Font, Brushes.Black, 320, y + 4);
            e.Graphics.DrawString("Reference " + (i * 819 + 1171), Font, Brushes.Black, 463, y + 4);
        }
        if (animation != null && animation.Enabled)
            e.Graphics.FillRectangle(Brushes.Teal, 218 + motion * 9, 270, 27, 21);
    }

    public void Animate(bool enabled)
    {
        BeginInvoke((Action)(() =>
        {
            if (animation == null)
            {
                animation = new System.Windows.Forms.Timer { Interval = 70 };
                animation.Tick += (s, e) => { motion = (motion + 1) % 18; Invalidate(); };
            }
            animation.Enabled = enabled;
            Invalidate();
        }));
    }

    public static SrezFixture Run()
    {
        var ready = new ManualResetEvent(false);
        var fixture = new SrezFixture();
        var thread = new Thread(() =>
        {
            fixture.StartPosition = FormStartPosition.Manual;
            fixture.Bounds = Screen.PrimaryScreen.Bounds;
            fixture.FormBorderStyle = FormBorderStyle.None;
            fixture.DoubleBuffered = true;
            fixture.Shown += (s, e) => { fixture.Activate(); ready.Set(); };
            Application.Run(fixture);
        });
        thread.IsBackground = true;
        thread.SetApartmentState(ApartmentState.STA);
        thread.Start();
        if (!ready.WaitOne(5000)) throw new InvalidOperationException("Fixture window did not appear.");
        return fixture;
    }
}

public static class SrezDesktop
{
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern IntPtr OpenInputDesktop(uint flags, bool inherit, uint access);
    [DllImport("user32.dll")] public static extern bool CloseDesktop(IntPtr desktop);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern void mouse_event(uint flags, uint dx, uint dy, uint data, UIntPtr extra);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindow(string cls, string name);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out R rect);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, UIntPtr w, IntPtr l);
    [DllImport("user32.dll")] public static extern uint GetClipboardSequenceNumber();
    [DllImport("user32.dll")] static extern bool OpenClipboard(IntPtr owner);
    [DllImport("user32.dll")] static extern bool CloseClipboard();
    [DllImport("user32.dll")] static extern IntPtr GetClipboardData(uint format);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr data);
    [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr data);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr window, IntPtr context);
    [DllImport("gdi32.dll")] static extern bool BitBlt(IntPtr dest, int dx, int dy, int width, int height, IntPtr source, int sx, int sy, uint operation);
    [StructLayout(LayoutKind.Sequential)] struct R { public int Left, Top, Right, Bottom; }
    public static Rectangle Bounds(IntPtr window)
    {
        R rect;
        if (!GetWindowRect(window, out rect)) return Rectangle.Empty;
        return Rectangle.FromLTRB(rect.Left, rect.Top, rect.Right, rect.Bottom);
    }
    public static IntPtr Window(string id)
    {
        string prefix = "\u0421\u0440\u0435\u0437 \u00b7 ";
        string title;
        switch (id)
        {
            case "overlay": title = prefix + "\u0417\u0430\u0445\u0432\u0430\u0442"; break;
            case "settings": title = prefix + "\u041d\u0430\u0441\u0442\u0440\u043e\u0439\u043a\u0438"; break;
            case "recorder": title = prefix + "\u0417\u0430\u043f\u0438\u0441\u044c"; break;
            case "preview": title = prefix + "\u0412\u0438\u0434\u0435\u043e"; break;
            case "pin": title = prefix + "\u0417\u0430\u043a\u0440\u0435\u043f\u043b\u0451\u043d\u043d\u044b\u0439 \u0441\u043d\u0438\u043c\u043e\u043a"; break;
            default: title = "SrezService"; break;
        }
        return FindWindow("SrezWindow", title);
    }
    public static void Click(int x, int y)
    {
        SetCursorPos(x, y);
        Thread.Sleep(45);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(40);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    public static void Drag(int left, int top, int right, int bottom)
    {
        SetCursorPos(left, top);
        Thread.Sleep(45);
        mouse_event(2, 0, 0, 0, UIntPtr.Zero);
        Thread.Sleep(45);
        SetCursorPos(right, bottom);
        Thread.Sleep(80);
        mouse_event(4, 0, 0, 0, UIntPtr.Zero);
    }
    public static int[] Image()
    {
        if (!OpenClipboard(IntPtr.Zero)) return null;
        try
        {
            IntPtr data = GetClipboardData(8);
            if (data == IntPtr.Zero) return null;
            IntPtr info = GlobalLock(data);
            if (info == IntPtr.Zero) return null;
            try
            {
                int w = Marshal.ReadInt32(info, 4), h = Math.Abs(Marshal.ReadInt32(info, 8));
                int hash = 17;
                for (int i = 0; i < w * h; i++) hash = unchecked(hash * 31 + Marshal.ReadInt32(info, 40 + i * 4));
                return new[] {w, h, hash};
            }
            finally { GlobalUnlock(data); }
        }
        finally { CloseClipboard(); }
    }
    public static Color Pixel(int x, int y)
    {
        using (var bmp = new Bitmap(1, 1))
        using (var g = Graphics.FromImage(bmp))
        {
            IntPtr source = GetDC(IntPtr.Zero), dest = g.GetHdc();
            try { BitBlt(dest, 0, 0, 1, 1, source, x, y, 0x40cc0020); }
            finally { g.ReleaseHdc(dest); ReleaseDC(IntPtr.Zero, source); }
            return bmp.GetPixel(0, 0);
        }
    }
}
'@

function Wait-Until($description, [scriptblock]$condition, $timeout = 15) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        if (& $condition) { return }
        Start-Sleep -Milliseconds 100
    } while ($clock.Elapsed.TotalSeconds -lt $timeout)
    throw "Desktop check failed: $description"
}
function Get-Window($name) { [SrezDesktop]::Window($name) }
function Visible($name) { [SrezDesktop]::IsWindowVisible((Get-Window $name)) }
function Message($window, $code) {
    if (![SrezDesktop]::PostMessage($window, $code, [UIntPtr]::Zero, [IntPtr]::Zero)) {
        throw "Cannot post message $code to $window"
    }
}
function Start-Capture {
    [void][SrezDesktop]::SetCursorPos($sx + 100, $sy + 180)
    Message $service 32779
    Wait-Until 'capture overlay opens' { Visible 'overlay' }
}
function Select-Mode($buttonX, $toolbarWidth) {
    $left = [int][Math]::Floor(($screen.Width - $toolbarWidth) / 2)
    [SrezDesktop]::Click($sx + $left + $buttonX, $sy + 40)
    Start-Sleep -Milliseconds 200
}
function Select-Area { [SrezDesktop]::Drag($left, $top, $right, $bottom) }
function Get-Image([uint32]$since) {
    Wait-Until 'clipboard updates with an image' {
        ([SrezDesktop]::GetClipboardSequenceNumber() -ne $since) -and $null -ne [SrezDesktop]::Image()
    }
    [SrezDesktop]::Image()
}
function Recorder-Visible { Visible 'recorder' }
function Readable-Length($file) {
    try {
        $stream = [IO.File]::Open($file, 'Open', 'Read', 'ReadWrite')
        try { $stream.Length } finally { $stream.Dispose() }
    } catch [IO.IOException] {
        0
    }
}

[void][SrezDesktop]::SetProcessDPIAware()
$inputDesktop = [SrezDesktop]::OpenInputDesktop(0, $false, 0x101)
if ($inputDesktop -eq [IntPtr]::Zero) {
    Write-Host 'Desktop smoke skipped: no interactive input desktop.'
    exit 0
}
[void][SrezDesktop]::CloseDesktop($inputDesktop)
$screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$sx = $screen.X
$sy = $screen.Y
if ($screen.Width -lt 800 -or $screen.Height -lt 640 -or ![SrezDesktop]::SetCursorPos($sx + 5, $sy + 5)) {
    Write-Host 'Desktop smoke skipped: no usable 800x640 desktop.'
    exit 0
}
$left = $sx + 120
$top = $sy + 188
$right = $sx + 664
$bottom = $sy + 424

$root = Join-Path $env:TEMP ('srez-desktop-' + [guid]::NewGuid())
New-Item -ItemType Directory $root | Out-Null
$local = $env:LOCALAPPDATA
$app = $null
try {
    $msiArguments = "/a `"$Package`" /qn TARGETDIR=`"$root`" /l*v `"$root\extract.log`""
    $extract = Start-Process msiexec.exe -ArgumentList $msiArguments -Wait -PassThru
    if ($extract.ExitCode -notin 0, 3010) { throw "Extracting MSI failed: $($extract.ExitCode)" }
    $binary = Get-ChildItem $root -Recurse -Filter 'Srez.exe' | Select-Object -First 1
    if (!$binary) { throw 'Srez.exe is missing from package.' }
    $env:LOCALAPPDATA = Join-Path $root 'profile'
    $profileDir = Join-Path $env:LOCALAPPDATA 'Srez'
    $videos = Join-Path $root 'recordings'
    New-Item -ItemType Directory $profileDir, $videos | Out-Null
    @{
        default_mode = 'Shot'; remember_mode = $false; take_snipping_shortcut = $false
        fps = 30; cursor = $false; mic = $false; sound = $false; folder = $videos
    } | ConvertTo-Json | Set-Content -Encoding ASCII (Join-Path $profileDir 'settings.json')
    $fixture = [SrezFixture]::Run()
    $app = Start-Process $binary.FullName -PassThru
    Wait-Until 'Srez service window exists' { (Get-Window 'service') -ne [IntPtr]::Zero }
    $service = Get-Window 'service'
    Message $service 32780
    Wait-Until 'settings opens' { Visible 'settings' }
    Message (Get-Window 'settings') 16
    Wait-Until 'settings closes' { !(Visible 'settings') }

    $before = [SrezDesktop]::GetClipboardSequenceNumber()
    Start-Capture
    Select-Area
    $shot = Get-Image $before
    if ($shot[0] -ne ($right - $left) -or $shot[1] -ne ($bottom - $top)) { throw 'Wrong screenshot dimensions.' }
    Message $service 32784
    Wait-Until 'snapshot pins' { Visible 'pin' }
    $pin = [SrezDesktop]::Bounds((Get-Window 'pin'))
    [SrezDesktop]::Click($pin.X + 55, $pin.Y + 20)
    Message (Get-Window 'pin') 16
    Wait-Until 'pin closes' { !(Visible 'pin') }

    $before = [SrezDesktop]::GetClipboardSequenceNumber()
    Start-Capture
    Select-Mode 426 490
    $repeat = Get-Image $before
    if ($repeat[0] -ne $shot[0] -or $repeat[1] -ne $shot[1]) { throw 'Repeat capture dimensions changed.' }

    $before = [SrezDesktop]::GetClipboardSequenceNumber()
    Start-Capture
    Select-Mode 260 490
    Select-Area
    $panelX = [int](($left + $right - 458) / 2)
    $panelY = $bottom + 13
    [SrezDesktop]::Click($panelX + 85, $panelY + 25)
    [SrezDesktop]::Click($panelX + 90, $panelY + 50 + 7 + 6 + 34 + 17)
    [SrezDesktop]::Drag($left + 30, $top + 40, $left + 230, $top + 60)
    [SrezDesktop]::Click($panelX + 407, $panelY + 25)
    $edit = Get-Image $before
    if ($edit[2] -eq $shot[2]) { throw 'Annotated image is identical to original.' }

    Write-Host 'Settings, screenshot, repeat, pin and brush menu passed.'
    Start-Capture
    Select-Mode 180 490
    Select-Area
    $videoX = $sx + [int][Math]::Floor(($screen.Width - 550) / 2)
    [SrezDesktop]::Click($videoX + 460, $sy + 126)
    Wait-Until 'recording bar appears' { Recorder-Visible }
    $fixture.Animate($true)
    $bar = [SrezDesktop]::Bounds((Get-Window 'recorder'))
    $region = [Drawing.Rectangle]::FromLTRB($left, $top, $right, $bottom)
    if ($bar.IntersectsWith($region)) { throw 'Recorder controls overlap the recording.' }
    Wait-Until 'outside area dims' { ([SrezDesktop]::Pixel($sx + 35, $top + 25)).R -lt 180 }
    if (([SrezDesktop]::Pixel($right - 5, $bottom - 5)).R -lt 180) { throw 'The recording area is dimmed.' }
    $clicks = $fixture.Clicks
    [SrezDesktop]::Click($left + 205, $top + 80)
    [SrezDesktop]::Click($sx + 35, $top + 25)
    Wait-Until 'both clicks reach the app under the dimmer' { $fixture.Clicks -ge $clicks + 2 }
    $startup = [Diagnostics.Stopwatch]::StartNew()
    do {
        $raw = Get-ChildItem (Join-Path $profileDir 'MediaCache') -Filter '*-raw.mp4' |
            Select-Object -First 1
        $bytes = if ($raw) { Readable-Length $raw.FullName } else { 0 }
        if ($bytes -gt 1024) { break }
        Start-Sleep -Milliseconds 150
    } while ((Recorder-Visible) -and $startup.Elapsed.TotalSeconds -lt 12)
    Write-Host "Live recording file length: directory $($raw.Length), open handle $bytes."
    Start-Sleep -Milliseconds 1200
    if (!(Recorder-Visible) -or (Visible 'preview')) { throw 'A normal click stopped recording.' }
    [SrezDesktop]::Click($bar.X + 180, $bar.Y + 23)
    Wait-Until 'recording preview opens after clicking Stop' { Visible 'preview' } 25
    $fixture.Animate($false)
    $saved = Get-ChildItem $videos -Filter '*.mp4' | Select-Object -First 1
    if (!$saved -or $saved.Length -lt 1024) { throw 'No MP4 after recording.' }
    Wait-Until 'dimmer clears after stop' { ([SrezDesktop]::Pixel($sx + 35, $top + 25)).R -gt 180 }

    $preview = [SrezDesktop]::Bounds((Get-Window 'preview'))
    $scale = $preview.Width / 650.0
    [SrezDesktop]::Drag($preview.X + 34 * $scale, $preview.Y + 354 * $scale,
        $preview.X + 103 * $scale, $preview.Y + 354 * $scale)
    $before = [SrezDesktop]::GetClipboardSequenceNumber()
    [SrezDesktop]::Click($preview.X + 99 * $scale, $preview.Y + 525 * $scale)
    Wait-Until 'MP4 export completes' { [SrezDesktop]::GetClipboardSequenceNumber() -ne $before } 35
    $mp4 = [Windows.Forms.Clipboard]::GetFileDropList()[0]
    if (!(Test-Path $mp4) -or [IO.Path]::GetExtension($mp4) -ne '.mp4') { throw 'Copy MP4 did not put a valid file in the clipboard.' }

    [SrezDesktop]::Click($preview.X + 120 * $scale, $preview.Y + 410 * $scale)
    $before = [SrezDesktop]::GetClipboardSequenceNumber()
    [SrezDesktop]::Click($preview.X + 99 * $scale, $preview.Y + 525 * $scale)
    Wait-Until 'GIF export completes' { [SrezDesktop]::GetClipboardSequenceNumber() -ne $before } 35
    $gif = [Windows.Forms.Clipboard]::GetFileDropList()[0]
    if (!(Test-Path $gif) -or [IO.Path]::GetExtension($gif) -ne '.gif') { throw 'Copy GIF did not put a valid file in the clipboard.' }
    Write-Host 'Video: dimmer, click-through, deliberate stop, trim, MP4 and GIF export passed.'

    Message (Get-Window 'preview') 16
    Wait-Until 'preview closes' { !(Visible 'preview') }
    $before = [SrezDesktop]::GetClipboardSequenceNumber()
    Start-Capture
    Select-Mode 350 490
    Select-Area
    $scrollX = $sx + [int][Math]::Floor(($screen.Width - 454) / 2)
    [SrezDesktop]::Click($scrollX + 380, $sy + 82)
    Wait-Until 'scrolling capture yields a clipboard image' {
        [SrezDesktop]::GetClipboardSequenceNumber() -ne $before
    } 25
    $long = Get-Image $before
    if ($long[0] -ne $shot[0] -or $long[1] -le $shot[1]) { throw 'Scrolling capture did not extend the image.' }
    Write-Host 'Automatic scrolling capture passed.'
} catch {
    if ($profileDir) {
        $cache = Join-Path $profileDir 'MediaCache'
        if (Test-Path $cache) {
            Get-ChildItem $cache -Recurse | Select-Object Name, Length | Out-String | Write-Host
            Get-ChildItem $cache -Filter '*.log' | ForEach-Object {
                Get-Content $_.FullName -Tail 10 | Write-Host
            }
        }
    }
    throw
} finally {
    if ($app -and !$app.HasExited) { Stop-Process -Id $app.Id -Force }
    $env:LOCALAPPDATA = $local
}
