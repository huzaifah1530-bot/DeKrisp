# Plan: DeKrisp's own virtual microphone, and an installer

Written 2026-12-22 from research done that day. Nothing in here is built yet except where it says so.

## 1. What DeKrisp does today

DeKrisp's engine writes the processed mic into a playback device, and other apps record from that device's
matching recording side. The app no longer has an output picker: it picks the device itself
(`controller::virtual_mic_output`), in this order:

1. a device whose name starts with `DeKrisp` (reserved for our own driver, see section 3)
2. `CABLE Input` (VB-Cable)
3. nothing: Home shows "No virtual mic" with a **Get VB-Cable** button, and Connect is disabled.

## 2. What it takes to make "our own" microphone

Findings, with sources:

- **Windows has no API to create an audio device from an app.** It needs a kernel-mode audio driver
  (Microsoft Q&A and Stack Overflow answers say the same: "no win32 API to create audio devices on the fly").
- **Windows only loads kernel drivers signed through Microsoft.** Since Windows 10 1607, drivers must be signed via
  the Hardware Dev Center, and opening that account requires an **EV code-signing certificate**
  ([Microsoft: driver signing policy](https://learn.microsoft.com/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-)).
  Attestation signing is described as a testing path, and from the second half of 2027 production drivers must pass
  HLK testing and WHCP certification
  ([Microsoft blog](https://techcommunity.microsoft.com/blog/hardware-dev-center/driver-certification-requirements-are-changing-attestation-signing-for-testing-w/4583417)).
- **An open-source driver exists, but its "Signed" release is not loadable.** `VirtualDrivers/Virtual-Audio-Driver`
  (MIT, built from Microsoft's Sysvad sample) provides a virtual speaker and a virtual mic. I downloaded its 25.7.14
  "Signed" release and checked it: it is signed by the SignPath Foundation (GlobalSign), and
  `signtool verify /kp` fails with "Signing Cert does not chain to a Microsoft Root Cert". Windows would refuse it unless
  test-signing mode is on (Secure Boot off, desktop watermark), which is not acceptable for friends.
- **VB-Cable** (the driver you already use) is donationware: free for end users, but distribution needs an agreement
  with VB-Audio ([vb-audio.com](https://vb-audio.com/Cable/)). So we do not bundle it.
- **Discord's signing:** not possible. A code-signing certificate is Discord Inc.'s private identity, and signing
  our files with it (or asking to) would be impersonation. We also would not get a kernel driver signed that way.

## 3. Options for the virtual mic

| | What it is | Name in apps | Cost | Works for friends |
|---|---|---|---|---|
| **A. VB-Cable (now)** | App auto-detects CABLE Input; user picks "CABLE Output" as mic | "CABLE Output" | free | yes, they install VB-Cable once |
| **B. Our own driver** | Fork the MIT driver, rename it "DeKrisp Microphone", feed it from our engine, get it signed | "DeKrisp Microphone" | EV certificate (several hundred USD/year), Hardware Dev Center account, a signing submission per driver build, later HLK/WHCP | yes, nothing else to install |
| **C. A then B** | Ship A now. When a signed driver exists, the app prefers any device named `DeKrisp...` automatically (already coded) | | | |

Recommendation: **C**. Option B is real work in C++/WDK plus a yearly cost, and it needs a Windows VM with test-signing
for development. The existing design already fits it: our engine plays into the driver's playback side and the driver
loops it to the "DeKrisp Microphone" recording side, so the DeKrisp app itself would not change.

Idea, not verified: after installing VB-Cable, rename its recording endpoint to "DeKrisp Microphone" through the
endpoint's property store (needs admin; Windows or a VB-Cable reinstall may reset it).

## 4. The installer (MSI)

- **Tool:** WiX Toolset v5 (`dotnet tool install --global wix`; the .NET 10 SDK is already installed).
- **Build:** `cargo build --release` -> stage files -> `wix build`. One command from a script, no manual steps.
- **Contents:** `dekrisp.exe` (Inter font is embedded), `icons\*.svg`, `app-icon.png`. Per-machine install to
  `Program Files\DeKrisp` (needed once there is a driver), Start-menu shortcut with the icon, an uninstall entry, and a fixed
  upgrade code so a newer MSI replaces an older one.
- **Not in the installer:** Discord's engine files (copied from the user's own Discord Phoenix on first run, signature checked),
  and VB-Cable.
- **Optional feature "Virtual microphone driver":** only once we own a Microsoft-signed driver. Install with
  `pnputil /add-driver DeKrisp.inf /install`; uninstall with `pnputil /delete-driver ... /uninstall`.
- **Before the first MSI:** switch the Rust build to a static C runtime (`-C target-feature=+crt-static`) so friends do not
  need the Visual C++ redistributable. Not done yet.
- **First run on a friend's PC:** needs Discord Phoenix installed once (to copy the engine from), and VB-Cable until option B exists.

## 5. Signing the MSI and exe

| Route | Result | Cost |
|---|---|---|
| Unsigned | "Unknown publisher" and a SmartScreen "Windows protected your PC" page; user clicks More info, then Run anyway | free |
| SignPath Foundation | Free signing for open-source projects; this is what the VirtualDrivers project uses. Needs a public repo with an OSI license and approval; not guaranteed for a project that depends on Discord's files | free |
| Azure Trusted Signing | Cheap monthly signing; eligibility depends on country and account type (check before relying on it) | about $10 a month |
| Purchased code-signing certificate (OV or EV) | Proper publisher name | roughly $100 to $500 a year |

A new publisher still gets SmartScreen warnings until it builds reputation, so signing reduces the warning but may not remove it at first.

## 6. Decisions needed from you

1. Is option C (VB-Cable now, own driver later) fine?
2. Are you willing to pay for an EV certificate later to ship our own driver, or is VB-Cable enough?
3. Should the repo go public (GitHub)? That decides whether SignPath is possible.

## 7. Order of work

1. Static CRT, version number, and a `build-msi.ps1` that makes a first unsigned MSI.
2. Test the MSI on a clean Windows VM (install, first run, upgrade, uninstall).
3. Signing route (section 5), once decided.
4. Own driver (option B), only if decided.

## 8. Decisions made

- **2026-12-22:** Everything ships unsigned; users accept the "Unknown publisher" warning. The virtual mic is VB-Cable (option A) and the app prefers any `DeKrisp...` device if one ever exists. Our own driver (option B) is parked: an unsigned kernel driver is refused by Windows outright (not just warned about), so it needs either a paid EV certificate or test-signing mode on every PC.

- **2026-12-22 (later):** The Output Device picker is back in Settings, defaulting to CABLE Input (VB-Cable). If the user has not chosen an output and VB-Cable is missing, Home shows 'No virtual mic' with a Get VB-Cable button.

- **2026-12-22 (later):** Unsigned per-user MSI built and tested (see LOG.md). WiX v5 is used because v7 requires accepting an EULA.
