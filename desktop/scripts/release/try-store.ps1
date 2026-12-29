# Installs the package for the Microsoft Store that is in the folder, opens it, and runs the certification
# kit where there is one. The Store signs the real package, so this signs a copy, with a certificate of
# this machine alone. Only for a machine that goes away: it makes Windows trust that certificate.
param([Parameter(Mandatory)][string]$Folder, [Parameter(Mandatory)][string]$Report)
$ErrorActionPreference = "Stop"
$ProgressPreference = "SilentlyContinue"

$made = Get-Item "$Folder\*.msix"
if (@($made).Count -ne 1) { throw "there are $(@($made).Count) packages, not one" }
$identity = Get-Content "$PSScriptRoot\..\..\packaging\windows\store\identity.json" -Raw | ConvertFrom-Json
New-Item -ItemType Directory -Force $Report | Out-Null

$copy = "$env:RUNNER_TEMP\$($made.Name)"
Copy-Item $made.FullName $copy
$certificate = New-SelfSignedCertificate -Type Custom -Subject $identity.publisher -KeyUsage DigitalSignature `
  -CertStoreLocation Cert:\CurrentUser\My -TextExtension "2.5.29.37={text}1.3.6.1.5.5.7.3.3", "2.5.29.19={text}"
Export-Certificate -Cert $certificate -FilePath "$env:RUNNER_TEMP\store.cer" | Out-Null
foreach ($store in "TrustedPeople", "Root") {
  Import-Certificate -FilePath "$env:RUNNER_TEMP\store.cer" -CertStoreLocation "Cert:\LocalMachine\$store" | Out-Null
}
$signtool = Get-Item "${env:ProgramFiles(x86)}\Windows Kits\10\bin\10.*\x64\signtool.exe" | Select-Object -Last 1
& $signtool.FullName sign /fd SHA256 /sha1 $certificate.Thumbprint $copy
if ($LASTEXITCODE -ne 0) { throw "signtool ended with $LASTEXITCODE" }

"installing a signed copy of $($made.Name), SHA-256 $((Get-FileHash $made.FullName).Hash)"
Add-AppxPackage $copy
$package = Get-AppxPackage $identity.name
"$($package.PackageFullName) is in $($package.InstallLocation)"
Start-Process explorer.exe "shell:AppsFolder\$($package.PackageFamilyName)!audie"
Start-Sleep 30
$app = @(Get-CimInstance Win32_Process -Filter "Name = 'fazer-ai-audie.exe'" |
  Where-Object { $_.ExecutablePath -like "$($package.InstallLocation)\*" })
if ($app.Count -eq 0) { throw "the app is not open after 30 s" }
"open after 30 s: $($app[0].ExecutablePath)"
$app | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
Start-Sleep 3
Remove-AppxPackage $package.PackageFullName

$kit = "${env:ProgramFiles(x86)}\Windows Kits\10\App Certification Kit\appcert.exe"
if ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") { "the certification kit only runs on x64"; exit 0 }
& $kit reset
$result = "$Report\certification.xml"
$run = Start-Process $kit -ArgumentList "test -appxpackagepath `"$copy`" -reportoutputpath `"$result`"" -PassThru -NoNewWindow
# With this read, ExitCode is still there after the end.
$null = $run.Handle
if (-not $run.WaitForExit(40 * 60 * 1000)) { Stop-Process -Id $run.Id -Force; throw "the certification kit did not end" }
if (-not (Test-Path $result)) { throw "the certification kit ended with $($run.ExitCode) and no report" }
$answer = [xml](Get-Content $result)
foreach ($test in $answer.SelectNodes("//TEST")) {
  $outcome = $test.RESULT.InnerText
  if ($outcome -ne "PASS") { "$outcome, optional $($test.OPTIONAL): $($test.NAME)" }
}
"certification: $($answer.REPORT.OVERALL_RESULT)"
if ($answer.REPORT.OVERALL_RESULT -ne "PASS") { throw "the package is not ready for the Store" }
