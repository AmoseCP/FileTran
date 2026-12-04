param(
    [ValidateSet('x64', 'ARM64')]
    [string] $Architecture = [System.Runtime.InteropServices.RuntimeInformation]::OSArchitecture.ToString()
)

$target, $archive = switch ($Architecture) {
    'x64'   { 'x86_64-pc-windows-msvc', 'FileTran-Windows-x64.zip' }
    'ARM64' { 'aarch64-pc-windows-msvc', 'FileTran-Windows-ARM64.zip' }
}

$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    $runtime = "target.${target}.rustflags=['-C', 'target-feature=+crt-static']"
    cargo build --locked --release --target $target --config $runtime
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }

    $staging = Join-Path ([System.IO.Path]::GetTempPath()) ("filetran-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $staging | Out-Null
    try {
        Copy-Item "target/$target/release/filetran.exe" (Join-Path $staging 'FileTran.exe')
        Copy-Item assets/NotoSansSC-OFL.txt $staging
        New-Item -Force -ItemType Directory -Path dist | Out-Null
        Compress-Archive -Path (Join-Path $staging '*') -DestinationPath "dist/$archive" -Force
    }
    finally {
        Remove-Item -Recurse -Force $staging
    }
}
finally {
    Pop-Location
}
