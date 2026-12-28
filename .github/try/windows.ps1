# Installs Sung as a person does, starts it, installs over it while it runs, and removes it. If there
# is a folder for pictures it is used for them in between:
# windows.ps1 INSTALLER ARCHIVE VERSION [FOLDER_FOR_PICTURES]
param([string]$Installer, [string]$Archive, [string]$Version, [string]$Pictures)
$ErrorActionPreference = 'Stop'
$There = "$env:LOCALAPPDATA\Programs\Sung"
$Data = "$env:APPDATA\Sung"
$Link = "$env:APPDATA\Microsoft\Windows\Start Menu\Programs\Sung.lnk"

function Expect($what, $is) {
  if (-not $is) { throw "Not so: $what" }
  Write-Host "ok: $what"
}

function Install {
  $log = "$env:RUNNER_TEMP\install.txt"
  $done = Start-Process $Installer '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=$log" -Wait -PassThru
  if ($done.ExitCode) { Get-Content $log; throw "The installer ended with $($done.ExitCode)" }
}

function Helpers($folder) {
  & "$env:ProgramFiles\Git\bin\bash.exe" "$PSScriptRoot/helpers.sh" "$folder\helpers" "$folder\helpers\python\python.exe"
  Expect "the helpers in $folder work" ($LASTEXITCODE -eq 0)
}

Expand-Archive $Archive "$env:RUNNER_TEMP\portable"
$said = & "$env:RUNNER_TEMP\portable\Sung\Sung.exe" --version | Out-String
Expect "the portable one is $Version" ($said.Trim() -eq "Sung $Version")
Helpers "$env:RUNNER_TEMP\portable\Sung"

Install
$said = & "$There\Sung.exe" --version | Out-String
Expect "it is $Version" ($said.Trim() -eq "Sung $Version")
$about = (Get-Item "$There\Sung.exe").VersionInfo
Expect "Explorer knows its version and name" ($about.ProductVersion -like "$Version*" -and $about.FileDescription -eq 'Sung')
Expect "it is in the start menu" (Test-Path $Link)
$name = (New-Object -ComObject Shell.Application).NameSpace((Split-Path $Link)).ParseName('Sung.lnk').ExtendedProperty('System.AppUserModel.ID')
Expect "by the name Windows knows it by" ($name -eq 'io.github.yappologistic.sung-next')
Helpers $There
$size = (Get-ChildItem $There -Recurse -File | Measure-Object Length -Sum).Sum
Write-Host "Bytes: installer $((Get-Item $Installer).Length), archive $((Get-Item $Archive).Length)," `
  "installed $size, program $((Get-Item "$There\Sung.exe").Length)"

if ($Pictures) {
  & "$PSScriptRoot/../screen/windows.ps1" "$There\Sung.exe" $Pictures
  Expect "it can be used" ($LASTEXITCODE -eq 0)
}

Start-Process $Link
Start-Sleep 10
$first = Get-Process Sung
Expect "it runs" $first
Expect "it has a window" ($first.MainWindowHandle -ne 0)
Expect "it keeps its library" (Test-Path "$Data\library.db")
Install
Expect "the one that ran has ended" $first.HasExited
Expect "it is there again" (Test-Path "$There\Sung.exe")

Start-Process "$There\Sung.exe"
Start-Sleep 8
Start-Process "$There\unins000.exe" '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART' -Wait
Start-Sleep 5
Expect "it is gone" (-not (Test-Path $There) -and -not (Test-Path $Link))
Expect "and does not run" (-not (Get-Process Sung -ErrorAction SilentlyContinue))
Expect "the library stays" (Test-Path "$Data\library.db")
