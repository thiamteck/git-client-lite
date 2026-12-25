# Stops if a version tag does not match the version in Cargo.toml.
param([Parameter(Mandatory)][string]$Tag)
$version = (Select-String -Path "$PSScriptRoot\..\Cargo.toml" -Pattern '^version = "(.+)"').Matches[0].Groups[1].Value
if ($Tag -cne "v$version") { throw "The tag is $Tag, but Cargo.toml has the version $version" }
