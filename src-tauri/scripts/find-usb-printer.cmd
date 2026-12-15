@echo off
setlocal
echo USB printer identification / Read only
echo Wait until no orders are printing. Disconnect ONLY the USB cable of the printer.
pause
powershell.exe -NoProfile -Command "$ErrorActionPreference='Stop'; function Devices { Get-CimInstance Win32_PnPEntity -Filter 'Present = TRUE' | Where-Object { $_.PNPDeviceID -match '^(USB|USBPRINT|FTDIBUS)\\' } }; $before=@((Devices).PNPDeviceID); Read-Host 'Reconnect the printer USB cable, wait 5 seconds, then press Enter'; $added=@(Devices | Where-Object { $_.PNPDeviceID -notin $before }); if (!$added.Count) { Write-Host 'No new USB device detected.' }; foreach ($item in $added) { $item | Select-Object Name,Service,PNPClass,Status,@{Name='Hardware';Expression={($_.PNPDeviceID -split '\\')[1]}} | Format-List }"
pause
