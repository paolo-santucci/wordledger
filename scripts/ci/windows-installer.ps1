# Steps of the windows-installer and packaged-gates jobs, one action per call.
# Evidence: PARTIAL (windows-installer) until a CI run exists.
#
#   windows-installer.ps1 -Action install
#   windows-installer.ps1 -Action session-check -Language it|en
#   windows-installer.ps1 -Action uninstall
#   windows-installer.ps1 -Action data-dir-assert
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet('install', 'session-check', 'uninstall', 'data-dir-assert')]
    [string]$Action,
    [ValidateSet('it', 'en')]
    [string]$Language = 'en',
    [string]$InstallerGlob = 'dist/*.exe',
    [string]$LogDirectory = (Join-Path $env:RUNNER_TEMP 'installer-logs')
)
$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force -Path $LogDirectory | Out-Null
$installDirectory = Join-Path $env:LOCALAPPDATA 'Programs\WordLegger'
$stateFile = Join-Path $LogDirectory 'data-directories.txt'

function Invoke-Checked([string]$File, [string[]]$Arguments, [string]$Log) {
    & $File @Arguments *>&1 | Tee-Object -FilePath $Log
    if ($LASTEXITCODE -ne 0) { throw "$File exited with $LASTEXITCODE" }
}

switch ($Action) {
    'install' {
        $installer = (Get-ChildItem $InstallerGlob | Select-Object -First 1).FullName
        if (-not $installer) { throw "No installer matches $InstallerGlob" }
        Invoke-Checked $installer @(
            '/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', '/CURRENTUSER',
            '/LANG=english', "/LOG=$LogDirectory\install.log"
        ) "$LogDirectory\install-output.txt"
        foreach ($exe in 'wordlegger', 'wordlegger-cli', 'wordlegger-mcp', 'wordlegger-render-worker') {
            if (-not (Test-Path (Join-Path $installDirectory "$exe.exe"))) { throw "Not installed: $exe.exe" }
        }
    }
    'session-check' {
        # The synthetic profile keeps the check away from any real data.
        $profile = "ci-smoke-$Language"
        $env:WORDLEGGER_DEV_PROFILE = $profile
        $env:LANGUAGE = $Language
        $env:LC_ALL = @{ it = 'it_IT.UTF-8'; en = 'en_US.UTF-8' }[$Language]
        $cli = Join-Path $installDirectory 'wordlegger-cli.exe'
        Invoke-Checked $cli @('session', 'check') "$LogDirectory\session-check-$Language.txt"
        $found = Get-ChildItem -Path $env:APPDATA, $env:LOCALAPPDATA -Recurse -Directory -Filter "dev-$profile" -ErrorAction SilentlyContinue |
            Select-Object -First 1
        if (-not $found) { throw "The session check left no data directory for $profile" }
        Add-Content -Path $stateFile -Value $found.FullName
    }
    'uninstall' {
        $uninstaller = Get-ChildItem $installDirectory -Filter 'unins*.exe' | Select-Object -First 1
        if (-not $uninstaller) { throw 'No uninstaller found' }
        Invoke-Checked $uninstaller.FullName @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') "$LogDirectory\uninstall-output.txt"
        if (Test-Path (Join-Path $installDirectory 'wordlegger-cli.exe')) { throw 'The executables remain after the uninstall' }
    }
    'data-dir-assert' {
        if (-not (Test-Path $stateFile)) { throw 'No data directory was recorded' }
        $directories = @(Get-Content $stateFile)
        if ($directories.Count -lt 2) { throw 'Expected one data directory per language' }
        foreach ($directory in $directories) {
            if (-not (Test-Path $directory)) { throw "The uninstall removed the data directory $directory" }
            Write-Output "kept: $directory"
        }
    }
}
