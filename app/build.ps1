# Builds the relay using the (partial) Visual Studio + Windows SDK install on this machine.
$m   = "C:\Program Files\Microsoft Visual Studio\18\Insiders\VC\Tools\MSVC\14.51.36231"
$sdk = "C:\Program Files (x86)\Windows Kits\10\Lib\10.0.26100.0"
$env:LIB = "$m\lib\onecore\x64;$sdk\um\x64;$sdk\ucrt\x64"
$env:PATH = "$m\bin\HostX64\x64;" + $env:PATH
Set-Location $PSScriptRoot
cargo build --release $args 2>&1 | ForEach-Object { "$_" }
