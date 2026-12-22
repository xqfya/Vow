# Teaches Windows about .vow files, for the current user only:
#   - a "Vow source file" type with its own icon, opened in your code editor
#   - "Run with Vow" when you right-click a .vow file
#
#   powershell -ExecutionPolicy Bypass -File windows\install.ps1 [-Uninstall] [-ResetChoice]
#
# If you once picked an app for .vow with "Always use this app", Windows keeps
# using that app and its icon. -ResetChoice forgets that pick.
param([switch]$Uninstall, [switch]$ResetChoice)
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
$classes = 'HKCU:\Software\Classes'
$type = "$classes\Vow.Source"
$ext = "$classes\.vow"
$menu = "$classes\SystemFileAssociations\.vow\shell\VowRun"
$choice = 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.vow'

function Set-Default($key, $value) {
    if (-not (Test-Path $key)) { New-Item $key -Force | Out-Null }
    Set-Item $key $value
}
function Get-Default($key) { if (Test-Path $key) { (Get-Item $key).GetValue('') } }

if ($Uninstall) {
    if ((Get-Default $ext) -eq 'Vow.Source') {
        $before = (Get-Item $type -ErrorAction SilentlyContinue).GetValue('Before')
        if ($before) { Set-Item $ext $before } else { Remove-Item $ext -Recurse }
    }
    foreach ($key in $type, $menu) { if (Test-Path $key) { Remove-Item $key -Recurse } }
    Write-Output 'Removed the Vow file type.'
} else {
    $vow = "$root\vow.exe"
    if (-not (Test-Path $vow)) { throw "$vow is missing; build it first (see README.md)" }
    $editor = @("$env:LOCALAPPDATA\Programs\Microsoft VS Code\Code.exe", "$env:ProgramFiles\Microsoft VS Code\Code.exe",
        "$env:LOCALAPPDATA\Programs\cursor\Cursor.exe", "$env:ProgramFiles\cursor\Cursor.exe", "$env:WINDIR\notepad.exe") | Where-Object { Test-Path $_ } | Select-Object -First 1

    $before = Get-Default $ext
    Set-Default $type 'Vow source file'
    if ($before -and $before -ne 'Vow.Source') { New-ItemProperty $type Before -Value $before -Force | Out-Null }
    New-ItemProperty $type Compiler -Value $vow -Force | Out-Null
    Set-Default "$type\DefaultIcon" "$root\assets\vow-file.ico"
    Set-Default "$type\shell\open\command" "`"$editor`" `"%1`""
    Set-Default $ext 'Vow.Source'

    # Kept apart from the type, so it shows whichever app opens .vow files.
    Set-Default $menu 'Run with Vow'
    New-ItemProperty $menu Icon -Value "$root\assets\vow.ico" -Force | Out-Null
    Set-Default "$menu\command" "cmd.exe /d /c `"`"$vow`" run `"%1`" & echo. & pause`""
    Write-Output "Added the Vow file type. Files open in $editor."

    $user = [Microsoft.Win32.Registry]::CurrentUser
    $pick = $user.OpenSubKey("$choice\UserChoice")
    if ($pick) {
        $app = $pick.GetValue('ProgId'); $pick.Close()
        if ($app -ne 'Vow.Source') {
            if ($ResetChoice) {
                $user.DeleteSubKeyTree("$choice\UserChoice")
                Write-Output "Forgot the earlier pick for .vow files ($app)."
            } else {
                Write-Output "Windows still uses your earlier pick for .vow files ($app), so its icon shows. Run again with -ResetChoice to use the Vow one."
            }
        }
    }
}

# Tell Explorer to reload its icons and menus.
Add-Type -Namespace Vow -Name Shell -MemberDefinition '[DllImport("shell32.dll")] public static extern void SHChangeNotify(int id, uint flags, IntPtr a, IntPtr b);'
[Vow.Shell]::SHChangeNotify(0x08000000, 0, [IntPtr]::Zero, [IntPtr]::Zero)
