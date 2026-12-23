# Installs TakeNote 1.3.0, updates it the way the app does, checks the result and uninstalls it.
param([string]$Setup)
$ErrorActionPreference = 'Stop'
$guid = 'd45e23c2-9159-5053-8891-04b7f2d2e587'
$dir = "$env:LOCALAPPDATA\Programs\TakeNote"
$lnk = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\TakeNote.lnk"
function Check($name, $ok) { if ($ok) { "ok   $name" } else { "FAIL $name"; $script:failed = $true } }
function AppId($file) {
  $shell = New-Object -ComObject Shell.Application
  $shell.Namespace((Split-Path $file)).ParseName((Split-Path $file -Leaf)).ExtendedProperty('System.AppUserModel.ID')
}

Invoke-WebRequest 'https://github.com/omarchereef/take-note/releases/download/v1.3.0/TakeNote-Setup-1.3.0-x64.exe' -OutFile old.exe
Start-Process ./old.exe '/S' -Wait
Check '1.3.0 is installed where expected' (Test-Path "$dir\resources\app.asar")
Set-Content "$dir\my-own-file.txt" 'keep'
$old = Start-Process "$dir\TakeNote.exe" -PassThru
Start-Sleep 6

Start-Process (Resolve-Path $Setup) '/S', '--updated', '--force-run' -Wait
Start-Sleep 5
Check 'version 1.x was closed' $old.HasExited
Check 'its files are gone' (-not (Test-Path "$dir\resources") -and -not (Test-Path "$dir\ffmpeg.dll"))
Check 'other files are kept' (Test-Path "$dir\my-own-file.txt")
Check 'the new version runs' (@(Get-Process TakeNote -ErrorAction SilentlyContinue).Count -eq 1)
Check 'one entry in Installed apps' ((Get-ItemProperty "HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\$guid").DisplayVersion -ne '1.3.0')
Check 'the shortcut has the taskbar id' ((AppId $lnk) -eq 'com.omarchereef.takenote')
Check '.tnote has its icon' ((Get-ItemProperty 'HKCU:\Software\Classes\TakeNote Note\DefaultIcon').'(default)' -eq "$dir\tnote.ico")

Start-Process "$dir\Uninstall TakeNote.exe" '/S' -Wait
Start-Sleep 5
Check 'uninstall removes the app' (-not (Test-Path "$dir\TakeNote.exe") -and -not (Test-Path $lnk))
Check 'uninstall keeps settings' (Test-Path "$env:APPDATA\TakeNote\settings.json")
if ($script:failed) { exit 1 }
