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
        Invoke-Checked $cli @('--version') "$LogDirectory\session-check-$Language-version.txt"
        # A fresh profile has no dataset and the CLI policy is Disabled: the installed
        # CLI must fail closed (exit 3, ACCESS_DENIED). Only the owner-side GUI can
        # create a dataset or enable the CLI, so no data is created here.
        $output = & $cli clients list --format json 2>&1 | Out-String
        $code = $LASTEXITCODE
        # The expected exit 3 must not leak: pwsh -command ends with the last native exit code.
        $global:LASTEXITCODE = 0
        Set-Content -Path "$LogDirectory\session-check-$Language.txt" -Value $output
        Write-Output $output
        if ($code -ne 3 -or $output -notmatch 'ACCESS_DENIED') {
            throw "Expected the CLI to fail closed (exit 3, ACCESS_DENIED) on a fresh profile; got exit $code"
        }
        # Sentinel: the profile directory the application would use (ProjectDirs on
        # Windows: %LOCALAPPDATA%\WordLegger\WordLeggerDev\data\profiles\dev-<profile>).
        # It is created here, not by the application; the later steps only prove that
        # the uninstaller leaves a user-data location alone.
        $sentinel = Join-Path $env:LOCALAPPDATA "WordLegger\WordLeggerDev\data\profiles\dev-$profile"
        New-Item -ItemType Directory -Force -Path $sentinel | Out-Null
        Set-Content -Path (Join-Path $sentinel 'sentinel.txt') -Value 'created by windows-installer.ps1'
        Add-Content -Path $stateFile -Value $sentinel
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
