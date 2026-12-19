# Builds TabScreen.apk without Gradle: aapt2 -> javac -> d8 -> zipalign -> apksigner.
# Requires the Android SDK (build-tools 34.0.0, platform android-34) and a JDK on PATH.
$ErrorActionPreference = "Stop"

$root = Split-Path -Parent $MyInvocation.MyCommand.Path
$sdk = if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { "C:\Android\Sdk" }
$bt = Join-Path $sdk "build-tools\36.0.0"
if (-not (Test-Path (Join-Path $bt "d8.bat"))) {
    $bt = Join-Path $sdk "build-tools\34.0.0"
}
$androidJar = Join-Path $sdk "platforms\android-34\android.jar"
$out = Join-Path $root "build"
$keystore = Join-Path $root "debug.keystore"
$apk = Join-Path $root "TabScreen.apk"

foreach ($tool in @("$bt\aapt2.exe", "$bt\d8.bat", "$bt\zipalign.exe", "$bt\apksigner.bat", $androidJar)) {
    if (-not (Test-Path $tool)) { throw "missing: $tool" }
}

if (Test-Path $out) { Remove-Item -Recurse -Force $out }
New-Item -ItemType Directory -Force $out, "$out\classes", "$out\dex" | Out-Null

Write-Host "1/7 aapt2 compile"
$res = Join-Path $root "res"
$resZip = "$out\res.zip"
& "$bt\aapt2.exe" compile --dir $res -o $resZip
if ($LASTEXITCODE -ne 0) { throw "aapt2 compile failed" }

Write-Host "2/7 aapt2 link"
& "$bt\aapt2.exe" link -o "$out\unsigned.apk" -I $androidJar `
    --manifest "$root\AndroidManifest.xml" `
    -R $resZip `
    --min-sdk-version 26 --target-sdk-version 34 `
    --version-code 10000 --version-name "1.0.0"
if ($LASTEXITCODE -ne 0) { throw "aapt2 link failed" }

Write-Host "3/7 javac"
$sources = Get-ChildItem -Recurse -Filter *.java (Join-Path $root "src") | ForEach-Object { $_.FullName }
& javac -encoding UTF-8 -source 8 -target 8 -bootclasspath $androidJar -d "$out\classes" @sources
if ($LASTEXITCODE -ne 0) { throw "javac failed" }

Write-Host "4/7 d8"
& jar cf "$out\classes.jar" -C "$out\classes" .
& "$bt\d8.bat" --lib $androidJar --min-api 26 --output "$out\dex" "$out\classes.jar"
if ($LASTEXITCODE -ne 0) { throw "d8 failed" }

Write-Host "5/7 add classes.dex"
Add-Type -AssemblyName System.IO.Compression
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [System.IO.Compression.ZipFile]::Open("$out\unsigned.apk", "Update")
$old = $zip.GetEntry("classes.dex")
if ($old) { $old.Delete() }
[System.IO.Compression.ZipFileExtensions]::CreateEntryFromFile(
    $zip, "$out\dex\classes.dex", "classes.dex", "Optimal") | Out-Null
$zip.Dispose()

Write-Host "6/7 zipalign"
& "$bt\zipalign.exe" -f 4 "$out\unsigned.apk" "$out\aligned.apk"
if ($LASTEXITCODE -ne 0) { throw "zipalign failed" }

Write-Host "7/7 sign"
if (-not (Test-Path $keystore)) {
    & keytool -genkeypair -keystore $keystore -storepass android -keypass android `
        -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 `
        -dname "CN=Android Debug,O=Android,C=US"
    if ($LASTEXITCODE -ne 0) { throw "keytool failed" }
}
if (Test-Path $apk) { Remove-Item -Force $apk }
& "$bt\apksigner.bat" sign --ks $keystore --ks-pass pass:android --key-pass pass:android --out $apk "$out\aligned.apk"
if ($LASTEXITCODE -ne 0) { throw "apksigner failed" }
& "$bt\apksigner.bat" verify $apk
if ($LASTEXITCODE -ne 0) { throw "apksigner verify failed" }

Write-Host ""
Write-Host "APK: $apk"
Write-Host "Install: $sdk\platform-tools\adb.exe install -r `"$apk`""
