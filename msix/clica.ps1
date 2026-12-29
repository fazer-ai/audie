Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
foreach ($p in (Get-Process fazer-ai-audie)) {
  $c = New-Object Windows.Automation.PropertyCondition ([Windows.Automation.AutomationElement]::ProcessIdProperty), $p.Id
  foreach ($w in [Windows.Automation.AutomationElement]::RootElement.FindAll("Children", $c)) {
    foreach ($i in 1..15) { foreach ($e in $w.FindAll("Descendants", [Windows.Automation.Condition]::TrueCondition)) {
      $x = $null
      if ($e.Current.Name -match "^Geral" -and $e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$x)) { $x.Invoke(); "clicked by another process"; exit 0 }
    }; Start-Sleep 1 }
  }
}
"not found"
