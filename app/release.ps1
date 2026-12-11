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
# Needs the updater key at %USERPROFILE%\.tauri\dnevnikd.key (never commit it).
# The APK is signed with the Android release key %USERPROFILE%\.tauri\dnevnikd-android.jks
# (alias "dnevnikd"); the first run creates it. Its password comes from
# $env:DNEVNIKD_KEYSTORE_PASSWORD, or is asked for. Back up the .jks and its password: Android only
# installs an update signed with the same key, so losing it means everyone reinstalls the app.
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
$key = Join-Path $env:USERPROFILE ".tauri\dnevnikd.key"
if (-not (Test-Path $key)) { throw "Updater signing key not found: $key" }
$cargo = Join-Path $root "src-tauri\Cargo.toml"

if ($Version) {
    $text = Get-Content $cargo -Raw
    $text = [regex]::Replace($text, '(?m)^version = "[^"]+"', "version = `"$Version`"", 1)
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
        $jks = Join-Path $env:USERPROFILE ".tauri\dnevnikd-android.jks"
        if (-not $env:DNEVNIKD_KEYSTORE_PASSWORD) {
            $secure = Read-Host "Android keystore password" -AsSecureString
            $env:DNEVNIKD_KEYSTORE_PASSWORD = [Runtime.InteropServices.Marshal]::PtrToStringBSTR(
                [Runtime.InteropServices.Marshal]::SecureStringToBSTR($secure))
        }
        if ($env:DNEVNIKD_KEYSTORE_PASSWORD.Length -lt 6) { throw "Keystore password must be at least 6 characters" }
        if (-not (Test-Path $jks)) {
            Write-Host "Creating Android release key $jks" -ForegroundColor Yellow
            & "$env:JAVA_HOME\bin\keytool.exe" -genkeypair -keystore $jks -storetype PKCS12 -alias dnevnikd `
                -keyalg RSA -keysize 4096 -validity 36500 -dname "CN=dnevnikd" `
                -storepass $env:DNEVNIKD_KEYSTORE_PASSWORD -keypass $env:DNEVNIKD_KEYSTORE_PASSWORD
            if ($LASTEXITCODE) { throw "keytool failed" }
            Write-Host "BACK UP $jks AND ITS PASSWORD. Without them no installed app can be updated." -ForegroundColor Yellow
        }
        $env:DNEVNIKD_KEYSTORE = $jks
        # Gradle packages APKs incrementally into the old file and can leave the replaced native
        # library inside it as dead space (v0.1.0 carried ~200 MB of it), so start from no APK.
        $apkDir = Join-Path $root "src-tauri\gen\android\app\build\outputs\apk"
        if (Test-Path $apkDir) { Remove-Item -Recurse -Force $apkDir }
        # Release build: optimized, stripped Rust library ([profile.release] in Cargo.toml), signed
        # by build.gradle.kts with the key above.
        cargo tauri android build --apk --target aarch64
        if ($LASTEXITCODE) { throw "Android build failed" }
        $apk = Join-Path $apkDir "universal\release\app-universal-release.apk"
        if (-not (Test-Path $apk)) { throw "Signed APK not found: $apk (unsigned build? check DNEVNIKD_KEYSTORE)" }
        $mb = [math]::Round((Get-Item $apk).Length / 1MB, 1)
        Write-Host "APK: $mb MB"
        if ($mb -gt 60) { throw "APK is $mb MB, expected well under 60 MB: check it is a release build" }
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
