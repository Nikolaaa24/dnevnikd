# Builds a signed dnevnikd release into app\release\<version>\ (installer, APK, their .sig
# files and latest.json, which installed apps read to update themselves).
#
#   .\release.ps1 -Version 0.2.0 -Notes "Šta je novo"            # build only
#   .\release.ps1 -Version 0.2.0 -Notes "Šta je novo" -Publish   # + GitHub release v0.2.0 (gh CLI)
#   .\release.ps1 -SkipWindows                                    # Android only, current version
#
# Apps update from …/releases/latest/download/latest.json, so publishing the release is the
# moment every installed app sees it. A release with -SkipWindows/-SkipAndroid offers no update
# to that platform.
#
# Needs the keys in key\ at the repo root (gitignored, never commit): dnevnikd.key (updater)
# and keystore.properties + dnevnikd-release.jks (Android).
# The single version source is src-tauri\Cargo.toml.
param(
    [string]$Version,
    [switch]$SkipWindows,
    [switch]$SkipAndroid,
    [string]$Notes,
    [switch]$Publish,
    [string]$Repo = "Nikolaaa24/dnevnikd"
)
# Cmdlets stop on error; native tools (cargo, gh) are checked via $LASTEXITCODE, because in
# Windows PowerShell 5.1 their normal stderr output would count as an error under "Stop".
$PSDefaultParameterValues["*:ErrorAction"] = "Stop"
$root = $PSScriptRoot
$keyDir = Join-Path (Split-Path $root -Parent) "key"
$key = Join-Path $keyDir "dnevnikd.key"
if (-not (Test-Path $key)) { throw "Updater signing key not found: $key" }
$cargo = Join-Path $root "src-tauri\Cargo.toml"

if ($Version) {
    $text = Get-Content $cargo -Raw
    # only the first match (the [package] version); the static [regex]::Replace has no count
    $text = ([regex]'(?m)^version = "[^"]+"').Replace($text, "version = `"$Version`"", 1)
    [IO.File]::WriteAllText($cargo, $text)
    Write-Host "version -> $Version"
}
$Version = ([regex]::Match((Get-Content $cargo -Raw), '(?m)^version = "([^"]+)"')).Groups[1].Value
$out = Join-Path $root "release\$Version"
New-Item -ItemType Directory -Force $out | Out-Null

# the key contents (signer sign does not accept a path here, tauri build accepts both)
$env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim()
$env:TAURI_SIGNING_PRIVATE_KEY_PASSWORD = ""

Push-Location $root
try {
    if (-not $SkipWindows) {
        cargo tauri build --bundles nsis
        if ($LASTEXITCODE) { throw "Windows build failed" }
        $exe = Get-ChildItem (Join-Path $root "target\release\bundle\nsis") -Filter "*_${Version}_*-setup.exe" | Select-Object -First 1
        if (-not $exe) { throw "NSIS installer not found" }
        Copy-Item $exe.FullName "$out\dnevnikd_${Version}_x64-setup.exe"
        Copy-Item "$($exe.FullName).sig" "$out\dnevnikd_${Version}_x64-setup.exe.sig"
    }
    if (-not $SkipAndroid) {
        $env:ANDROID_HOME = "$env:LOCALAPPDATA\Android\Sdk"
        $env:NDK_HOME = (Get-ChildItem "$env:ANDROID_HOME\ndk" | Sort-Object Name | Select-Object -Last 1).FullName
        $env:JAVA_HOME = "$env:LOCALAPPDATA\Programs\jdk-21"
        # Release build (optimized, stripped Rust, R8), signed with the release key from
        # key\keystore.properties or the DNEVNIKD_KEYSTORE* env vars.
        # Android only installs an update signed with the same certificate as the installed app,
        # so this key must never change (back it up) - and installs of the old debug-signed
        # builds have to be uninstalled once before this build will install.
        $ksProps = Join-Path $keyDir "keystore.properties"
        if (-not (Test-Path $ksProps) -and -not $env:DNEVNIKD_KEYSTORE) {
            throw "Android release key not configured: create $ksProps (storeFile, storePassword, keyAlias, keyPassword) or set DNEVNIKD_KEYSTORE*"
        }
        # Android version from Cargo.toml (Tauri does not regenerate tauri.properties on build).
        # versionCode = major*1000000 + minor*1000 + patch, the same formula Tauri uses.
        $v = [version]($Version -replace '[-+].*$', '')
        $code = $v.Major * 1000000 + $v.Minor * 1000 + $v.Build
        [IO.File]::WriteAllText((Join-Path $root "src-tauri\gen\android\app\tauri.properties"),
            "tauri.android.versionName=$Version`ntauri.android.versionCode=$code`n")
        cargo tauri android build --apk --target aarch64
        if ($LASTEXITCODE) { throw "Android build failed" }
        $apk = Join-Path $root "src-tauri\gen\android\app\build\outputs\apk\universal\release\app-universal-release.apk"
        if (-not (Test-Path $apk)) {
            throw "Signed release APK not found: $apk (unsigned output means the keystore was not picked up)"
        }
        $dst = "$out\dnevnikd_${Version}_android.apk"
        Copy-Item $apk $dst
        # key and password come from TAURI_SIGNING_PRIVATE_KEY(_PASSWORD) set above
        cargo tauri signer sign $dst
        if ($LASTEXITCODE) { throw "Signing the APK failed" }
    }
    # latest.json (Tauri static updater format); urls point at this version's release assets
    $platforms = [ordered]@{}
    $files = @{ "windows-x86_64" = "dnevnikd_${Version}_x64-setup.exe"; "android-aarch64" = "dnevnikd_${Version}_android.apk" }
    foreach ($p in $files.Keys) {
        $file = Join-Path $out $files[$p]
        if ((Test-Path $file) -and (Test-Path "$file.sig")) {
            $platforms[$p] = [ordered]@{
                signature = (Get-Content "$file.sig" -Raw).Trim()
                url = "https://github.com/$Repo/releases/download/v$Version/$($files[$p])"
            }
        }
    }
    if ($platforms.Count -eq 0) { throw "Nothing built to release" }
    $latest = [ordered]@{
        version = $Version
        notes = $(if ($Notes) { $Notes } else { "" })
        pub_date = (Get-Date).ToUniversalTime().ToString("yyyy-MM-ddTHH:mm:ssZ")
        platforms = $platforms
    }
    [IO.File]::WriteAllText("$out\latest.json", ($latest | ConvertTo-Json -Depth 5), (New-Object Text.UTF8Encoding $false))
    if ($Notes) { [IO.File]::WriteAllText("$out\NOTES.md", $Notes, (New-Object Text.UTF8Encoding $false)) }

    if ($Publish) {
        $assets = Get-ChildItem $out -File | Where-Object Name -ne "NOTES.md" | ForEach-Object FullName
        gh release create "v$Version" @assets --repo $Repo --title "dnevnikd $Version" --notes $(if ($Notes) { $Notes } else { "dnevnikd $Version" })
        if ($LASTEXITCODE) { throw "gh release create failed" }
    }
} finally {
    Pop-Location
}
Write-Host "`nRelease $Version in $out" -ForegroundColor Green
Get-ChildItem $out | Format-Table Name, Length
if (-not $Publish) { Write-Host "Not published. Re-run with -Publish, or: gh release create v$Version <all files above> --repo $Repo" }
