param([switch]$StandardUser)

$ErrorActionPreference = 'Stop'
$env:PSModulePath = "$PSHOME\Modules;$env:PSModulePath"
$directory = $PSScriptRoot

if (!$StandardUser) {
    $account = 'sreztest'
    $password = ConvertTo-SecureString ("aB9!" + [guid]::NewGuid().ToString()) -AsPlainText -Force
    $standard = New-LocalUser -Name $account -Password $password
    $usersGroup = 'S-1-5-32-545'
    if ($standard.SID -notin (Get-LocalGroupMember -SID $usersGroup).SID) {
        Add-LocalGroupMember -SID $usersGroup -Member $standard
    }
    $user = "$env:COMPUTERNAME\$account"
    $work = Join-Path $env:PUBLIC "SrezTest-$([guid]::NewGuid())"
    New-Item -ItemType Directory $work | Out-Null
    Copy-Item (Join-Path $directory '*.msi'), $PSCommandPath -Destination $work
    & icacls.exe $work /grant "${user}:(OI)(CI)M" | Out-Null
    if ($LASTEXITCODE) { throw 'Could not grant access to the test directory.' }
    $credential = New-Object System.Management.Automation.PSCredential($user, $password)
    $script = Join-Path $work 'test-install.ps1'
    $process = Start-Process powershell.exe -Credential $credential -LoadUserProfile -Wait -PassThru `
        -WorkingDirectory $work -ArgumentList "-NoProfile -File `"$script`" -StandardUser"
    if ($process.ExitCode) {
        Get-ChildItem $work -Filter '*.log' | ForEach-Object {
            Write-Host $_.Name
            Get-Content $_.FullName -Tail 220
        }
        throw "MSI smoke tests exited with code $($process.ExitCode)."
    }
    Get-Content (Join-Path $work 'result.txt')
    return
}

trap {
    $_ | Out-String | Add-Content (Join-Path $directory 'test-error.log')
    exit 1
}

$windowsInstaller = New-Object -ComObject WindowsInstaller.Installer
function Get-ProductCode($Package) {
    $database = $windowsInstaller.OpenDatabase($Package, 0)
    $view = $database.OpenView('SELECT `Value` FROM `Property` WHERE `Property` = ''ProductCode''')
    [void]$view.Execute()
    $record = $view.Fetch()
    $product = $record.GetType().InvokeMember('StringData', 'GetProperty', $null, $record, @(1))
    [void]$view.Close()
    if ($product -notmatch '^\{[0-9A-Fa-f-]{36}\}$') { throw 'MSI ProductCode is invalid.' }
    return $product
}

function Get-ProductState([string]$Product) {
    [SrezTestInstaller]::MsiQueryProductStateW($Product)
}

function Get-Sha256($Path) {
    $stream = [IO.File]::OpenRead($Path)
    $sha = [Security.Cryptography.SHA256]::Create()
    try { [Convert]::ToBase64String($sha.ComputeHash($stream)) }
    finally { $sha.Dispose(); $stream.Dispose() }
}

function Invoke-Installer($Action, $Target, $Name, $Properties) {
    $log = Join-Path $directory "$Name.log"
    $arguments = "/$Action `"$Target`" /qn /norestart /l*v `"$log`" $Properties"
    $run = Start-Process msiexec.exe -ArgumentList $arguments -Wait -PassThru
    if ($run.ExitCode -notin 0, 3010) { throw "$Name failed with code $($run.ExitCode)." }
}

$sid = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
$profileKey = "HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList\$sid"
$profilePath = Get-ItemPropertyValue $profileKey 'ProfileImagePath'
$desktop = Join-Path $profilePath 'Desktop'
$localData = Join-Path $profilePath 'AppData\Local'
$env:USERPROFILE = $profilePath
$env:LOCALAPPDATA = $localData
$env:APPDATA = Join-Path $profilePath 'AppData\Roaming'
$env:TEMP = Join-Path $localData 'Temp'
$env:TMP = $env:TEMP
$programs = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$settings = Join-Path $localData 'Srez\settings.json'
$installKey = 'HKCU:\Software\Srez\Install'
$runKey = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$current = Join-Path $directory 'current.msi'
$previous = Join-Path $directory 'previous.msi'
$currentProduct = Get-ProductCode $current
$previousProduct = if (Test-Path $previous) { Get-ProductCode $previous }
New-Item -ItemType Directory -Force $desktop, $programs, $env:TEMP, (Split-Path $settings) | Out-Null
Add-Type @'
using System.Runtime.InteropServices;
public static class SrezTestInstaller
{
    [DllImport("msi.dll", CharSet = CharSet.Unicode, ExactSpelling = true)]
    public static extern int MsiQueryProductStateW(string product);
}
'@
Set-Content $settings '{"remember_last_mode":true}'
$settingsHash = Get-Sha256 $settings
$fresh = Join-Path $localData 'Srez fresh install'
Invoke-Installer i $current 'fresh' "INSTALLFOLDER=`"$fresh`" ADDLOCAL=Core"
if (!(Test-Path (Join-Path $fresh 'Srez.exe')) -or (Get-ProductState $currentProduct) -ne 5) { throw 'Fresh install failed.' }
Invoke-Installer x $currentProduct 'uninstall-fresh'

foreach ($enabled in $true, $false) {
    $folder = Join-Path $localData "Srez custom path $enabled"
    $location = "INSTALLFOLDER=`"$folder`""
    $features = if ($enabled) { 'Core,DesktopShortcut' } else { 'Core' }
    $options = "ADDLOCAL=$features SREZAUTORUN=$([int]$enabled)"
    $oldHash = $null
    if ($previousProduct -and $previousProduct -ne $currentProduct) {
        Invoke-Installer i $previous "previous-$enabled" "$location $options"
        $oldHash = Get-Sha256 (Join-Path $folder 'Srez.exe')
        $upgrade = if ($enabled) { "$location REINSTALL=ALL REINSTALLMODE=vomus" } else { '' }
        Invoke-Installer i $current "upgrade-$enabled" $upgrade
        if ((Get-ProductState $previousProduct) -eq 5) { throw 'Old product is still installed.' }
    } else {
        Invoke-Installer i $current "fresh-$enabled" "$location $options"
    }
    if ((Get-ProductState $currentProduct) -ne 5) { throw 'New product is not registered.' }
    if ((Get-ItemPropertyValue $installKey 'Path').TrimEnd('\') -ne $folder) { throw 'Install path changed.' }
    if (!(Test-Path (Join-Path $folder 'Srez.exe'))) { throw 'Executable was not installed.' }
    if ($oldHash -and (Get-Sha256 (Join-Path $folder 'Srez.exe')) -eq $oldHash) { throw 'Executable was not updated.' }
    if ((Get-Sha256 $settings) -ne $settingsHash) { throw 'Settings changed.' }
    if ([bool](Get-ItemPropertyValue $runKey 'Srez' -ErrorAction SilentlyContinue) -ne $enabled) { throw 'Startup preference changed.' }
    if ((Test-Path (Join-Path $desktop '*(Srez).lnk')) -ne $enabled) { throw 'Desktop shortcut preference changed.' }
    Invoke-Installer x $currentProduct "uninstall-$enabled"
}

if ($previousProduct -and $previousProduct -ne $currentProduct) {
    Set-Content (Join-Path $directory 'result.txt') "Fresh installs and upgrades tested for $previousProduct -> $currentProduct."
} else {
    Set-Content (Join-Path $directory 'result.txt') "Fresh installs tested for $currentProduct."
}
