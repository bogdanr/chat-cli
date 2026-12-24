# Installs or updates chat-cli on Windows:
#
#   irm https://raw.githubusercontent.com/bogdanr/chat-cli/master/install.ps1 | iex
#
# It downloads the prebuilt binary from GitHub Releases, checks its SHA-256,
# puts it in %LOCALAPPDATA%\Programs\chat-cli, and adds that folder to your user
# PATH. It needs no administrator rights.
#
# Optional environment variables:
#   CHAT_CLI_VERSION      a release such as 0.7.0 (default: the latest)
#   CHAT_CLI_INSTALL_DIR  where to put the binary

& {
    $ErrorActionPreference = 'Stop'
    # The progress bar slows Invoke-WebRequest down a lot in Windows PowerShell.
    $ProgressPreference = 'SilentlyContinue'
    [Net.ServicePointManager]::SecurityProtocol =
        [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12

    $repo = 'https://github.com/bogdanr/chat-cli'
    $name = 'chat-cli-x86_64-windows'

    if (-not [Environment]::Is64BitOperatingSystem) {
        throw 'chat-cli needs a 64-bit Windows.'
    }

    $version = if ($env:CHAT_CLI_VERSION) { $env:CHAT_CLI_VERSION } else { 'latest' }
    $base = if ($version -eq 'latest') {
        "$repo/releases/latest/download"
    } else {
        "$repo/releases/download/v$($version -replace '^v', '')"
    }
    $dir = if ($env:CHAT_CLI_INSTALL_DIR) {
        $env:CHAT_CLI_INSTALL_DIR
    } else {
        Join-Path $env:LOCALAPPDATA 'Programs\chat-cli'
    }

    $tmp = Join-Path ([IO.Path]::GetTempPath()) "chat-cli-$([Guid]::NewGuid())"
    New-Item -ItemType Directory -Path $tmp | Out-Null
    try {
        Write-Host "Downloading chat-cli ($version)..."
        $zip = Join-Path $tmp "$name.zip"
        $sums = Join-Path $tmp "$name.sha256"
        Invoke-WebRequest -UseBasicParsing "$base/$name.zip" -OutFile $zip
        Invoke-WebRequest -UseBasicParsing "$base/$name.sha256" -OutFile $sums

        $expected = ((Get-Content $sums -TotalCount 1) -split '\s+')[0]
        $actual = (Get-FileHash -Algorithm SHA256 $zip).Hash
        if ($expected -ne $actual) {
            throw "Checksum mismatch for $name.zip: expected $expected, got $actual"
        }

        Expand-Archive -Path $zip -DestinationPath $tmp
        $new = Join-Path $tmp "$name\chat-cli.exe"
        $installed = & $new --version
        if ($LASTEXITCODE -ne 0) { throw 'The downloaded binary does not run on this machine.' }

        New-Item -ItemType Directory -Force -Path $dir | Out-Null
        $exe = Join-Path $dir 'chat-cli.exe'
        try {
            Copy-Item -Force $new $exe
        } catch {
            throw "Could not write $exe. If chat-cli is running, quit it and try again. ($_)"
        }
    } finally {
        Remove-Item -Recurse -Force $tmp -ErrorAction SilentlyContinue
    }
    Write-Host "Installed $installed to $exe"

    # Read the raw value so entries such as %USERPROFILE%\bin stay unexpanded.
    $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Environment', $true)
    try {
        $userPath = [string]$key.GetValue('Path', '', 'DoNotExpandEnvironmentNames')
        if (($userPath -split ';') -notcontains $dir) {
            $joined = (@($userPath.TrimEnd(';'), $dir) | Where-Object { $_ }) -join ';'
            $key.SetValue('Path', $joined, 'ExpandString')
            # Setting any variable through .NET tells open programs to reload.
            [Environment]::SetEnvironmentVariable('CHAT_CLI_PATH_REFRESH', $null, 'User')
            Write-Host "Added $dir to your PATH. New terminals will find chat-cli."
        }
    } finally {
        $key.Close()
    }
    if (($env:Path -split ';') -notcontains $dir) { $env:Path = "$env:Path;$dir" }

    Write-Host ''
    Write-Host 'Start it:            chat-cli'
    # Look in the help instead of trying the command: Windows PowerShell turns
    # anything a program writes to stderr into an error that stops the script.
    if ((& $exe --help) -match '^\s+demo\b') { Write-Host 'Look around first:   chat-cli demo' }
    $global:LASTEXITCODE = 0
}
