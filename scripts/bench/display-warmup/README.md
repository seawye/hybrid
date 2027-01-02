# Block display startup probe

This optional Bukkit plugin moves the first use of the display wrapper and foreign
function bindings to POSTWORLD. It creates a detached draft, never inserts an entity,
and does no work after startup. It uses internal class names from the Hybrid Bukkit
Layer at 8a36588b with hybrid.entities 1.23. Other versions may skip the probe.
It is not bundled in the server.

Build from this folder with JDK 25 and the libraries directory from the matching
Open Bukkit installation. In PowerShell use the following commands.

```powershell
$cp = (Get-ChildItem $LibraryPath -Recurse -Filter '*.jar').FullName -join ';'
javac -proc:none -encoding UTF-8 -cp $cp -d classes DisplayWarmup.java
jar cf DisplayWarmup.jar -C classes DisplayWarmup.class plugin.yml
```

For a comparison, run the same scene after two fresh starts with identical plugins,
adding DisplayWarmup.jar to the plugins folder only for the second start. Report
both startup time and first-scene creation time. The log line "Display bindings
ready" measures the cost moved to startup. Include the cold run in results.
