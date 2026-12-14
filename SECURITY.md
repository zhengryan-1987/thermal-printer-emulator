# Security

## Reporting a vulnerability

Please report security issues privately, not in a public issue: use
[**Report a vulnerability**](https://github.com/AstrOOnauta/thermal-printer-emulator/security/advisories/new)
on GitHub. Include what you found, how to reproduce it, and the app version and OS.
You should get an answer within a week.

## What the app exposes

The emulator listens on a TCP port (9100 by default) on **every network interface**, so
POS terminals on other machines can print to it. Anyone who can reach that port can send
it data. By design:

- It only decodes ESC/POS print jobs. Connections that open with anything else (HTTP,
  TLS, PJL, plain text) are closed.
- Completed receipts are archived automatically in plain text in the local Orders
  folder. Limit access to that folder, review retention and protect backups.
  Clearing previews leaves the files intact. Logs omit receipt contents.
- Windows reprints send raster data to the selected installed printer on request.
  The original network commands are never replayed to that printer.
- Memory and connections are bounded: at most 16 connections, 16 MB per receipt, 32 MB
  of receipts, and idle connections are closed.
- The window cannot reach the network or the file system: only the Rust core does.
- Optional receipt forwarding sends text to one configured Bark, WeCom or Feishu
  endpoint over HTTPS. The URL is a secret stored in local settings in plain text.
  Protect that file and only enable forwarding for trusted networks and recipients.
  The destination service may retain receipt text.
- The app checks GitHub daily for updates. Updates are signed,
  and the app refuses one whose signature doesn't match its built-in public key.
- On Windows, the installer's firewall rule allows the app on private and domain
  networks, never public ones.

To restrict incoming print jobs to the local machine, pick **"only this computer"** in Settings: it then
listens on `127.0.0.1` only.

## Supported versions

Only the latest release gets fixes.
