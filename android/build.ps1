# Builds the Android app: dist\VRTalk-<version>.apk, with the version from the main Cargo.toml
# Needs the Android SDK (platform 35, build-tools 35.0.0, an NDK), a JDK 17 and
# "rustup target add aarch64-linux-android". No emulator, Gradle or Android Studio.
param([string]$Sdk = $(if ($env:ANDROID_HOME) { $env:ANDROID_HOME } else { 'D:\Software\AndroidSDK' }))
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$root = Split-Path $here
$out = "$root\target\android\apk"
$tools = "$Sdk\build-tools\35.0.0"
$platform = "$Sdk\platforms\android-35\android.jar"
$ndk = Get-ChildItem "$Sdk\ndk" -Directory | Sort-Object { [version]$_.Name } | Select-Object -Last 1
if (-not $ndk) { throw "No NDK in $Sdk\ndk" }
$llvm = "$($ndk.FullName)\toolchains\llvm\prebuilt\windows-x86_64\bin"
function Invoke-Step([string]$what, [scriptblock]$run) { Write-Host $what; & $run; if ($LASTEXITCODE -ne 0) { throw "$what failed" } }

$env:CARGO_TARGET_DIR = "$root\target\android"
$env:CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER = "$llvm\aarch64-linux-android28-clang.cmd"
$env:CC_aarch64_linux_android = "$llvm\aarch64-linux-android28-clang.cmd"
$env:AR_aarch64_linux_android = "$llvm\llvm-ar.exe"
$version = [regex]::Match((Get-Content "$root\Cargo.toml" -Raw), '(?m)^version = "(\d+\.\d+\.\d+)"').Groups[1].Value
if (-not $version) { throw 'No version was found in Cargo.toml.' }
# Android compares whole numbers: 0.1.2 is 102.
$number = $version.Split('.'); $code = 10000 * [int]$number[0] + 100 * [int]$number[1] + [int]$number[2]
Invoke-Step 'Building Ume' { cargo build --release --lib --target aarch64-linux-android --manifest-path "$here\native\Cargo.toml" }

if (Test-Path $out) { Remove-Item $out -Recurse -Force }
New-Item -ItemType Directory "$out\res\drawable-nodpi", "$out\gen", "$out\classes", "$out\apk\lib\arm64-v8a", "$root\dist" -Force | Out-Null
Copy-Item "$here\res\*" "$out\res" -Recurse -Force
Copy-Item "$root\assets\setup\welcome.png" "$out\res\drawable-nodpi\welcome.png"
Copy-Item "$root\target\android\aarch64-linux-android\release\libume.so" "$out\apk\lib\arm64-v8a\libume.so"

Invoke-Step 'Packing pictures and texts' { & "$tools\aapt2.exe" compile --dir "$out\res" -o "$out\res.zip" }
Invoke-Step 'Linking them' { & "$tools\aapt2.exe" link -o "$out\base.apk" -I $platform --manifest "$here\AndroidManifest.xml" --version-code $code --version-name $version --java "$out\gen" "$out\res.zip" }
$java = @(Get-ChildItem "$here\java", "$out\gen" -Recurse -Filter *.java | ForEach-Object FullName)
Invoke-Step 'Compiling Java' { javac -Xlint:-options -encoding UTF-8 --release 11 -classpath $platform -d "$out\classes" $java }
$classes = @(Get-ChildItem "$out\classes" -Recurse -Filter *.class | ForEach-Object FullName)
Invoke-Step 'Converting it for Android' { & "$tools\d8.bat" --release --min-api 28 --lib $platform --output "$out\apk" $classes }
Invoke-Step 'Putting it together' { jar --update --no-manifest --file "$out\base.apk" -C "$out\apk" . }
Invoke-Step 'Aligning' { & "$tools\zipalign.exe" -f -p 4 "$out\base.apk" "$out\aligned.apk" }

# The usual debug signature: good for testing on your own phone, not for a store.
$store = "$env:USERPROFILE\.android\debug.keystore"
if (-not (Test-Path $store)) {
    Invoke-Step 'Making a debug signature' { keytool -genkeypair -keystore $store -storepass android -keypass android -alias androiddebugkey -keyalg RSA -keysize 2048 -validity 10000 -dname 'CN=Android Debug,O=Android,C=US' }
}
$apk = "$root\dist\VRTalk-$version.apk"
Invoke-Step 'Signing' { & "$tools\apksigner.bat" sign --ks $store --ks-pass pass:android --ks-key-alias androiddebugkey --out $apk "$out\aligned.apk" }
Remove-Item "$apk.idsig" -ErrorAction SilentlyContinue
Write-Host "Ready: $apk"
