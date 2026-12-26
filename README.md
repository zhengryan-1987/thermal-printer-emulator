# Thermal Printer Emulator

[![Release](https://img.shields.io/github/v/release/AstrOOnauta/thermal-printer-emulator?label=release)](https://github.com/AstrOOnauta/thermal-printer-emulator/releases/latest) [![Tests](https://img.shields.io/github/actions/workflow/status/AstrOOnauta/thermal-printer-emulator/ci.yml?branch=main&label=tests)](https://github.com/AstrOOnauta/thermal-printer-emulator/actions/workflows/ci.yml) [![License: MIT](https://img.shields.io/badge/license-MIT-blue)](LICENSE) [![Platforms](https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-blue)](#installation) [![Built with Tauri](https://img.shields.io/badge/built%20with-Tauri%202-24c8db)](https://v2.tauri.app)

A free **ESC/POS printer emulator**: a virtual thermal receipt printer for Windows, macOS
and Linux. Point your point-of-sale software at it over the network (TCP port 9100),
print, and see the receipt on screen. Test receipt printing without a physical printer:
no paper, no hardware, no terminal.

<p align="center">
  <img src=".github/assets/receipts.png" width="420" alt="The Thermal Printer Emulator window showing a printed test receipt: text styles, accented characters, a barcode and a QR code on white paper with a torn edge">
</p>

<p align="center">
  <a href="https://github.com/AstrOOnauta/thermal-printer-emulator/releases/latest"><img src="https://img.shields.io/badge/Download-Windows%20%C2%B7%20macOS%20%C2%B7%20Linux-2563eb?style=for-the-badge" alt="Download for Windows, macOS and Linux"></a>
</p>

<p align="center">
  <b>Use it:</b> <a href="#installation">Installation</a> · <a href="#quick-start">Quick start</a> · <a href="#troubleshooting">Troubleshooting</a>
  &nbsp;|&nbsp;
  <b>Build it:</b> <a href="#run-from-source">Run from source</a> · <a href="CONTRIBUTING.md">Contributing</a>
</p>

> **Status: early development.** The emulator already receives and draws real ESC/POS
> jobs. Bug reports and feedback are welcome.

## Features

- **Works like a network receipt printer**: listens on TCP port 9100 (configurable), for
  POS software on this computer or anywhere on your network.
- **Draws what the printer would print**: fonts A and B, bold, underline, reverse, double
  width and height, alignment, margins, tab stops, code pages (CP437, CP850, CP858,
  WPC1252 and more), raster and column images, barcodes (UPC-A, EAN-13, EAN-8, CODE39,
  ITF, CODABAR, CODE128) and QR codes, on 80 or 58 mm paper.
- **Answers status requests** (`DLE EOT`, `GS r`, `GS I`) as an online printer with paper,
  so POS software that checks before printing goes ahead.
- **One receipt per cut**, with the cash drawer kick and the beeps a job asked for, and a
  printing sound.
- **Debugging tools**: copy a receipt as text, list the ESC/POS commands that printed it,
  save its raw bytes as a `.bin` and replay them later.
- **Stays out of the way**: keeps running in the system tray, can start at login, and
  counts new receipts on its icon.
- **Updates itself**: checks for a new version once a day and installs it when you click.
- **Light or dark**, paper zoom from 75 to 200 %, keyboard shortcuts, and an interface in
  English, Spanish, Brazilian Portuguese and Simplified Chinese.

## Installation

Download the installer for your system from the
[latest release](https://github.com/AstrOOnauta/thermal-printer-emulator/releases/latest):

| System                | File                                                             |
| --------------------- | ---------------------------------------------------------------- |
| Windows 10/11         | `*_x64-setup.exe`                                                |
| macOS 11+ (Intel/ARM) | `*_universal.dmg`                                                |
| Linux                 | `*.deb` (Debian/Ubuntu), `*.rpm` (Fedora/openSUSE), `*.AppImage` |

The files are named `thermal-printer-emulator_<version>_…`, for example
`thermal-printer-emulator_0.1.0_x64-setup.exe`.

The app is free and open source, and it is **not code-signed** (signing certificates are
paid), so your system asks for confirmation the first time you open it:

<details>
<summary><b>macOS</b></summary>

1. Drag the app from the disk image to **Applications** (run from the disk image, "Launch
   at login" would break once it is ejected).
2. Open the app once and close the warning.
3. Go to **System Settings → Privacy & Security**, scroll down and click **Open Anyway**.
   On macOS 14 and older, right-click the app and choose **Open** instead.

</details>

<details>
<summary><b>Windows</b></summary>

1. On the "Windows protected your PC" screen, click **More info → Run anyway**.
2. Allow the installer to make changes. It installs the app for all users and lets it
   through the Windows firewall on **private networks**, so other devices can print to
   the emulator. Public networks stay closed.

</details>

<details>
<summary><b>Linux</b></summary>

- Open the `.deb` or `.rpm` with your software center.
- For the AppImage, mark the file as executable (Properties → Permissions) before
  opening it. It needs `libfuse2` (`libfuse2t64` on Ubuntu 24.04 and later).
- On GNOME, the tray icon needs the
  [AppIndicator extension](https://extensions.gnome.org/extension/615/appindicator-support/).

</details>

### Run from source

To run it without installing, with [Node.js](https://nodejs.org) 24+, [Rust](https://rustup.rs)
and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) for your system:

```bash
git clone https://github.com/AstrOOnauta/thermal-printer-emulator.git
cd thermal-printer-emulator
corepack enable && yarn install
yarn tauri dev
```

[CONTRIBUTING.md](CONTRIBUTING.md) has the details, and how to build the installers.

## Quick start

1. **Open the emulator.** The window shows the address to print to, such as
   `192.168.1.20:9100`.
2. **Add a network printer in your POS software** (TCP/IP, "RAW" or "Socket"):
   `127.0.0.1:9100` when the POS runs on the same computer, or the address in the window
   from another device on the same network.
3. **Print.** The receipt appears in the window. A cut (`GS V`) ends one receipt and
   starts the next; so does closing the connection.

**Print test receipt** checks that the emulator works on this computer. It does not test
the network: for that, print from the other device.

A job must start with an ESC/POS command (`ESC @`, which initializes the printer, is the
usual one). Other traffic on the port, such as port scanners or plain text, is ignored.

### Print a test receipt from a terminal

macOS and Linux:

```bash
printf '\x1b@Hello, printer!\n\x1dV\x00' | nc 127.0.0.1 9100
```

On Linux, add `-N` to `nc` so it closes the connection when the input ends.

Windows (PowerShell):

```powershell
$printer = New-Object Net.Sockets.TcpClient('127.0.0.1', 9100)
$bytes = [byte[]]((0x1b, 0x40) + [Text.Encoding]::ASCII.GetBytes("Hello, printer!`n") + (0x1d, 0x56, 0x00))
$printer.GetStream().Write($bytes, 0, $bytes.Length)
$printer.Close()
```

### Print a test receipt from Python

With [python-escpos](https://github.com/python-escpos/python-escpos):

```python
from escpos.printer import Network

printer = Network("127.0.0.1", port=9100)
printer.hw("INIT")  # ESC @: start from the printer's defaults
printer.set(align="center", bold=True)
printer.text("Hello from python-escpos\n")
printer.qr("https://github.com/AstrOOnauta/thermal-printer-emulator")
printer.cut()
printer.close()
```

Any ESC/POS library that prints to a network printer works the same way: point it at
`127.0.0.1:9100`, or at the address in the window.

## FAQ

**Is it free?** Yes, free and open source under the MIT license.

**Does it emulate USB or serial printers?** No. It is a network printer (TCP), the way
most POS software talks to receipt printers. Point the POS at it as a network printer.

**Does it understand ZPL, StarPRNT or PDF?** No, only ESC/POS, the command language of
Epson and most thermal receipt printers. Other data is ignored.

**Where is the latest order?** New receipts appear at the top. Scroll down to read
older receipts. Click the ↑ notification to jump back to the newest one.

**Can I reprint one order?** On Windows, choose an installed ESC/POS printer in
**Settings → Local receipt printer**. Match its paper width to the receipt, then
click **Print** on a completed receipt. The queue must support RAW raster printing
(`GS v 0`). The app sends the preview at printer resolution without replaying cash
drawer commands. A reprint does not create another order or notification.

**USB printer missing from Windows queues?** In Settings, refresh devices and check
**Direct USB**. Windows USBPRINT interfaces are listed even without a print queue.
For VID_6868&PID_0200, the app also checks for a generic USB interface bound to
usbprint and displays the instance ID. It prefers the printer interface and never
retries on another interface once writing starts.
Select a compatible ESC/POS printer and print a test strip before reprinting an order.
Only one application may be able to use the device at a time. A virtual COM port,
WinUSB or a vendor SDK may require separate support. Do not replace a working driver.
To identify a device, run `src-tauri/scripts/find-usb-printer.cmd` while idle and
follow its disconnect/reconnect prompts. The tool only displays local device details.

**Are orders saved?** On Windows, optional Feishu Base sync replaces automatic CSV
export. Previous CSV files stay on disk. No orders are uploaded through this feature
until initialization succeeds. Chat notifications are configured separately.

1. Create a Feishu internal app and grant it permission to read and create tables,
   list fields, search records and add records. Publish the app version and give
   the app edit access to a dedicated Base.
2. In Settings → Feishu Base, enter the App ID, App Secret and direct
   `https://...feishu.cn/base/...` link or Base token. Test connection checks
   table listing only. It does not verify write permissions.
3. Select **Initialize and enable** to create missing tables and validate existing
   fields. Windows protects the saved configuration with current-user DPAPI.
4. Send a test receipt and check both tables. 订单表 stores full text, arrival time,
   payment data and the parsed item count. 商品明细表 stores recognized product
   lines. Both use 订单号. Without an order number, identical text on the same
   day shares a key. Unrecognized layouts can produce zero items.

Only new completed text receipts (including tests) sync. Image-only jobs are
ignored. Receipts over 20,000 characters or beyond the 100-entry memory queue
are skipped. Failed uploads retry automatically. Pending entries disappear on
exit or disable. Disabling removes the local configuration and leaves remote
records intact. Check the pending count before quitting.

The app keeps the latest 100 previews within 32 MB in memory. Only these previews
can be reprinted. Save the raw bytes separately if needed.

**Can I forward receipt text?** In **Settings → Receipt notifications**, choose one
destination, paste its full HTTPS URL and click **Apply**. Use **Send test** to check
delivery without sending a receipt. Select **Off** and apply to remove the URL.

- Bark: `https://api.day.app/DEVICE_KEY` (omit sample title and body).
  Chinese sales notifications show the serial number, payment method, amount
  paid and any explicit nonzero discount. The body lists recognized products,
  item numbers, unit prices, quantities with units and line amounts. The final
  row shows total quantity and amount, even when the item list is shortened.
  Bark inspects up to 64 KiB of text and
  limits the summary to 2048 bytes. Unrecognized sales may lack item details.
- WeCom: `https://qyapi.weixin.qq.com/cgi-bin/webhook/send?key=BOT_KEY`.
- Feishu: `https://open.feishu.cn/open-apis/bot/v2/hook/BOT_KEY`. Bots requiring a
  signed request are not supported.

Disabled by default. When enabled, completed text receipts, including test prints, go
to the selected service. This may expose customer information to group members. The
link is stored in plain text in local settings. Images and incomplete jobs are skipped.
WeCom and Feishu messages longer than 2045 UTF-8 bytes are shortened. Delivery is best effort, with no
retries or offline storage. Failed sends are logged without the URL or receipt.

**How can I get delivery alerts on Windows?**

1. Keep the merchant apps pointed at the physical printer. Install USBPcap with
   USBPcapCMD and select the Gprinter 58MBIII USB device (6868:0200) in Settings.
   To receive phone alerts, also save a Bark destination.
2. Enable **Delivery alerts → Monitor the USB receipt printer**. Wait for the
   listening status. Leave the emulator running in the tray. Stop any separate
   monitor using the same USBPcap interface.
3. Switch from **Virtual printer** to **Delivery orders**. The delivery tab
   lists the latest 50 recognized orders in memory, newest first, even if
   Bark is off or unreachable. Closing to the tray retains them. Quitting
   clears them. The virtual printer's Clear action only affects its own receipts.
4. Check the next normal order. A Bark title like `袋鼠来了#20（共2样）`
   identifies Meituan, pickup number 20 and two product lines. Taobao uses
   `桃桃来了`. Each line, such as `1、【A4黑白单面】【8个】文件打印`,
   shows its number, any printed options, quantity and name. Numbering
   continues across bags. The desktop keeps all parsed lines when the
   phone summary is shortened. Verify incomplete tickets in the merchant app.

USB monitoring is off by default. The emulator manages a hidden USBPcapCMD
process for the selected device. Print traffic from all apps sharing that printer
is filtered in memory. Only recognized text orders send alerts. Image-only
receipts and unsupported layouts can be missed. USB traffic cannot confirm
that paper came out. The observer never sends anything to the printer.

Recognized delivery tickets arriving over TCP also bypass completed previews,
manual reprints, sales notifications and Feishu Base. Only Bark receives the
delivery summary. Customer and delivery sections are excluded. Keep personal
details out of product names and options. Duplicate platform and pickup numbers
are suppressed for the local day while the app runs (last 512 successful alerts).

**What are the limits?** Up to 16 MB per receipt and 16 connections at once. A connection
that sends nothing for 5 minutes is closed.

**How does it update?** Once a day it checks GitHub for a new version. When there is one,
a banner shows at the top of the window (and an item in the tray menu): click **Restart
and update** to install it. Updates are signed, and the app checks the signature before
installing. With a `.deb` or `.rpm`, the button opens the download page instead, since
your package manager owns the app; the AppImage updates itself.

**Is it safe to leave running?** Limit access to Feishu records and legacy exports, which may contain customer information. To limit incoming jobs,
pick "only this computer" in **Settings**. See [SECURITY.md](SECURITY.md).

## Troubleshooting

<details>
<summary><b>Other devices can't print</b></summary>

- In **Settings**, check that the emulator listens on the **network**, not "only this
  computer".
- Both devices must be on the same network, and the POS must use the address shown in
  the window.
- **Windows**: the installer allows the app on private networks only. If your network
  is set to **Public**, switch it to **Private** (Settings → Network & internet → your
  network → Network profile type).
- **macOS**: if asked to allow incoming connections, choose **Allow**.

</details>

<details>
<summary><b>"Port 9100 is in use"</b></summary>

Another program holds the port: another emulator, a print server or a container. Close
it and the emulator starts on its own, or pick another port in **Settings** and point the
POS at it.

</details>

<details>
<summary><b>A receipt stays "Printing…"</b></summary>

The POS has not cut the paper or closed the connection yet. The receipt ends at the next
cut, when the connection closes, or after 5 minutes without data.

</details>

<details>
<summary><b>Characters print as <code>?</code></b></summary>

The code page in use lacks them. The POS selects one with `ESC t`; until it does, the
default code page in **Settings** applies.

For Chinese receipts, choose **Settings → Default code page → GBK** and reconnect the
POS. Set the POS to GBK (CP936). On 58 mm rolls, the preview and reprint
fit wide GBK text rows of up to 48 standard columns within the 384 printable
dots. Lines already fitting the roll retain their original size. The interface language is independent. **Settings →
Language → 简体中文** changes the window and tray immediately. The Chinese test receipt
selects GBK itself. The emulator reserves `ESC t 250` for GBK replay. This extension is
not a standard Epson table number.

</details>

<details>
<summary><b>Where are the logs and settings?</b></summary>

Open the logs from the tray (**Show logs**). They never contain what was printed, only
sizes and ids.

| System  | Logs                                                                | Settings                                                                      |
| ------- | ------------------------------------------------------------------- | ----------------------------------------------------------------------------- |
| macOS   | `~/Library/Logs/io.github.astroonauta.thermalprinteremulator/`      | `~/Library/Application Support/io.github.astroonauta.thermalprinteremulator/` |
| Windows | `%LOCALAPPDATA%\io.github.astroonauta.thermalprinteremulator\logs\` | `%APPDATA%\io.github.astroonauta.thermalprinteremulator\`                     |
| Linux   | `~/.local/share/io.github.astroonauta.thermalprinteremulator/logs/` | `~/.config/io.github.astroonauta.thermalprinteremulator/`                     |

</details>

<details>
<summary><b>How do I quit?</b></summary>

Closing the window keeps the emulator running in the tray. Quit from the tray menu, with
Ctrl+Q on Windows and Linux, or from the Dock on macOS.

</details>

Something else? [Open an issue](https://github.com/AstrOOnauta/thermal-printer-emulator/issues/new/choose):
the bug report asks for the log and the receipt's `.bin`, which usually tell the whole
story.

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) has
everything to build and run the project: prerequisites, scripts, architecture and
conventions.

## License

[MIT](LICENSE) · Made by [AstrOOnauta](https://github.com/AstrOOnauta)

<div align="center">
	<br>
	  Thanks for stopping by! 😁
	<br>
</div>
