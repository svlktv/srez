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
function Get-MsiProductProperty($Package, [ValidateSet('ProductCode', 'ProductVersion')]$Property) {
    $database = $windowsInstaller.OpenDatabase($Package, 0)
    $query = 'SELECT `Value` FROM `Property` WHERE `Property` = ''{0}''' -f $Property
    $view = $database.OpenView($query)
    [void]$view.Execute()
    $record = $view.Fetch()
    $value = $record.GetType().InvokeMember('StringData', 'GetProperty', $null, $record, @(1))
    [void]$view.Close()
    return $value
}

function Get-ProductCode($Package) {
    $code = Get-MsiProductProperty $Package 'ProductCode'
    if ($code -notmatch '^\{[0-9A-Fa-f-]{36}\}$') { throw 'MSI ProductCode is invalid.' }
    return $code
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
$older = Join-Path $directory 'older.msi'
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

$result = @("Fresh install tested for $currentProduct.")
if ($previousProduct -and $previousProduct -ne $currentProduct) {
    $result += "Previous-version upgrade tested for $previousProduct -> $currentProduct."
}

if (Test-Path $older) {
    $oldCode = Get-ProductCode $older
    $oldVersion = Get-MsiProductProperty $older 'ProductVersion'
    $currentVersion = Get-MsiProductProperty $current 'ProductVersion'
    $folder = Join-Path $localData 'Srez version skip'
    $app = Join-Path $folder 'Srez.exe'
    Invoke-Installer i $older 'older' "INSTALLFOLDER=`"$folder`" ADDLOCAL=Core,DesktopShortcut SREZAUTORUN=1"
    if ((Get-ProductState $oldCode) -ne 5) { throw 'Old fixture was not installed.' }
    $oldHash = Get-Sha256 $app

    $stage = Join-Path $directory 'staged update'
    New-Item -ItemType Directory $stage | Out-Null
    $stagedPackage = Join-Path $stage 'SrezUpdate.msi'
    $helper = Join-Path $stage 'SrezUpdate.exe'
    Copy-Item $current $stagedPackage
    Copy-Item $app $helper
    $digest = (Get-FileHash $stagedPackage -Algorithm SHA256).Hash
    $finished = Start-Process $env:ComSpec -ArgumentList '/d /c exit 0' -Wait -PassThru
    $update = Start-Process $helper -ArgumentList "--apply-update $digest $($finished.Id)" -PassThru
    if (!$update.WaitForExit(90000)) {
        $update.Kill()
        throw 'The old update helper did not exit.'
    }
    if ($update.ExitCode -ne 0) { throw "The old update helper failed with code $($update.ExitCode)." }
    Get-Process -Name 'Srez' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $app } | Stop-Process -Force

    if ((Get-ProductState $oldCode) -eq 5) { throw 'The skipped version remains installed.' }
    if ((Get-ProductState $currentProduct) -ne 5) { throw 'Target package was not installed directly.' }
    $exe = (Get-Item $app).VersionInfo
    $installedVersion = "$($exe.FileMajorPart).$($exe.FileMinorPart).$($exe.FileBuildPart)"
    if ($installedVersion -ne $currentVersion -or (Get-Sha256 $app) -eq $oldHash) { throw 'Unexpected executable version after the direct upgrade.' }
    if ((Get-ItemPropertyValue $installKey 'Path').TrimEnd('\') -ne $folder) { throw 'Install path changed on direct upgrade.' }
    if ((Get-Sha256 $settings) -ne $settingsHash) { throw 'Settings changed on direct upgrade.' }
    if (!(Get-ItemPropertyValue $runKey 'Srez' -ErrorAction SilentlyContinue)) { throw 'Startup preference changed on direct upgrade.' }
    if (!(Test-Path (Join-Path $desktop '*(Srez).lnk'))) { throw 'Desktop shortcut preference changed on direct upgrade.' }
    Invoke-Installer x $currentProduct 'uninstall-skip'
    $result += "Direct upgrade through the old update helper passed: $oldVersion -> $currentVersion."
}
Set-Content (Join-Path $directory 'result.txt') $result
