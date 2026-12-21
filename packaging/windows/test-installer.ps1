# Run on a clean Windows CI runner. Never replace an existing installation.
$ErrorActionPreference = 'Stop'
$app = Join-Path $env:LOCALAPPDATA 'Programs\Redline'
$link = Join-Path ([Environment]::GetFolderPath('Programs')) 'Redline.lnk'
if ((Test-Path $app) -or (Test-Path $link)) { throw 'Redline already installed' }

function Invoke-Setup($exe) {
    $process = Start-Process $exe -ArgumentList '/VERYSILENT /SUPPRESSMSGBOXES /NORESTART' -Wait -PassThru
    if ($process.ExitCode -ne 0) { throw "$exe returned $($process.ExitCode)" }
}

$installer = Resolve-Path 'setup\Redline-Setup.exe'
Invoke-Setup $installer
$shortcut = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
if ($shortcut.TargetPath -ne "$app\redline.exe") { throw 'Incorrect Start menu shortcut' }
if (!(Test-Path "$app\ffmpeg.exe") -or !(Test-Path "$app\assets\notices\ffmpeg\NOTICE.txt")) {
    throw 'Missing recording encoder or license'
}

# Reinstall to repair a missing encoder, then check every installed file.
Remove-Item "$app\ffmpeg.exe"
Invoke-Setup $installer
$source = (Resolve-Path dist).Path
Get-ChildItem $source -Recurse -File | ForEach-Object {
    $installed = Join-Path $app ([IO.Path]::GetRelativePath($source, $_.FullName))
    if ((Get-FileHash $installed).Hash -ne (Get-FileHash $_.FullName).Hash) {
        throw "Installed file differs from $($_.Name)"
    }
}
$check = Start-Process $shortcut.TargetPath -ArgumentList '--help' -Wait -PassThru
if ($check.ExitCode -ne 0) { throw 'Installed Redline failed to start' }

Invoke-Setup "$app\unins000.exe"
if ((Test-Path $link) -or (Test-Path "$app\redline.exe") -or (Test-Path "$app\ffmpeg.exe")) {
    throw 'Uninstall left a shortcut or binaries behind'
}
