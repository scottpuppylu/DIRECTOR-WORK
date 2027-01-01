# Makes two policy files from the Smart App Control policy that comes with Windows. It only writes files; the workflow applies them.
# Smart App Control without its cloud reputation = "only signed programs", which is what a new, unknown file meets.
param([string]$Out, [string]$Runner = '')
$ErrorActionPreference = 'Stop'
$from = "$env:windir\schemas\CodeIntegrity\ExamplePolicies\SmartAppControl.xml"
if (-not (Test-Path $from)) { Get-ChildItem (Split-Path $from) | Out-String | Write-Output; throw 'this Windows has no SmartAppControl.xml' }
New-Item -ItemType Directory -Force $Out | Out-Null
$base = Join-Path $Out 'base.xml'
Copy-Item $from $base -Force
Set-ItemProperty $base IsReadOnly $false
if ($Runner) {
  # GitHub's own programs on this machine must keep running: each of their files is allowed by its hash
  $mine = Join-Path $Out 'runner.xml'
  New-CIPolicy -FilePath $mine -ScanPath $Runner -Level Hash -UserPEs -MultiplePolicyFormat -WarningAction SilentlyContinue | Out-Null
  Merge-CIPolicy -PolicyPaths $base, $mine -OutputFilePath $base | Out-Null
}
$ids = @{ audit = '{5E26A001-0000-4000-8000-000000000001}'; enforce = '{5E26A001-0000-4000-8000-000000000002}' }
foreach ($kind in 'audit', 'enforce') {
  [xml]$x = Get-Content $base -Raw
  $off = 'Enabled:Intelligent Security Graph Authorization', 'Enabled:Conditional Windows Lockdown Policy', 'Enabled:Developer Mode Dynamic Code Trust', 'Enabled:Audit Mode'
  foreach ($r in @($x.SiPolicy.Rules.Rule)) { if ($off -contains $r.Option) { $x.SiPolicy.Rules.RemoveChild($r) | Out-Null } }
  if ($kind -eq 'audit') {
    $r = $x.CreateElement('Rule', $x.SiPolicy.NamespaceURI); $o = $x.CreateElement('Option', $x.SiPolicy.NamespaceURI)
    $o.InnerText = 'Enabled:Audit Mode'; $r.AppendChild($o) | Out-Null; $x.SiPolicy.Rules.AppendChild($r) | Out-Null
  }
  $x.SiPolicy.PolicyID = $ids[$kind]; $x.SiPolicy.BasePolicyID = $ids[$kind]
  foreach ($s in $x.SiPolicy.Settings.Setting) { if ($s.ValueName -eq 'Name') { $s.Value.String = "dw study $kind" } }
  $file = Join-Path $Out "$kind.xml"; $x.Save($file)
  ConvertFrom-CIPolicy -XmlFilePath $file -BinaryFilePath (Join-Path $Out "$kind.cip") | Out-Null
  '{0}: {1} bytes, options: {2}' -f $kind, (Get-Item (Join-Path $Out "$kind.cip")).Length, (@($x.SiPolicy.Rules.Rule | ForEach-Object { $_.Option }) -join '; ')
}
