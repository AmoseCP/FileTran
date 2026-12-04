$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    cargo build --locked --release
    if ($LASTEXITCODE -ne 0) { throw 'Cargo build failed' }

    $staging = Join-Path ([System.IO.Path]::GetTempPath()) ("filetran-" + [guid]::NewGuid())
    New-Item -ItemType Directory -Path $staging | Out-Null
    try {
        Copy-Item target/release/filetran.exe (Join-Path $staging 'FileTran.exe')
        Copy-Item assets/NotoSansSC-OFL.txt $staging
        New-Item -Force -ItemType Directory -Path dist | Out-Null
        Compress-Archive -Path (Join-Path $staging '*') -DestinationPath dist/FileTran-Windows-x64.zip -Force
    }
    finally {
        Remove-Item -Recurse -Force $staging
    }
}
finally {
    Pop-Location
}
