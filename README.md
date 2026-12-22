# DeKrisp

DeKrisp gives any app Discord's microphone processing (Krisp noise removal, echo cancellation and automatic gain) without running Discord.
It borrows the audio engine from your own Discord install, cleans up your mic, and sends the result to a virtual audio cable that other apps can use as a microphone.
Not affiliated with Discord or Krisp.

## What you need

- Windows 11 (tested). Windows 10 has not been tested.
- Discord with the **Phoenix** client (Discord > Settings > Phoenix), opened at least once. DeKrisp copies its audio engine from there.
- A virtual audio cable. [VB-Cable](https://vb-audio.com/Cable/) is free.

## Install

1. Download the zip from [Releases](../../releases) and extract it.
2. Run `DeKrisp-0.1.0.msi`. It installs for your user only, with no admin prompt.
3. The installer is not code-signed, so Windows shows "Windows protected your PC". Click **More info**, then **Run anyway**.

## Use

1. Open DeKrisp. On first run it copies the engine from your Discord and checks that it is signed by Discord Inc.
2. In **Settings**, pick your microphone. Leave the output on **CABLE Input**.
3. Click **Connect**. In Discord, OBS, a game or any other app, choose **CABLE Output** as the microphone.

Pick an **Input Profile**: Voice Isolation (Krisp on), Studio (no processing) or Custom (choose noise suppression, echo cancellation and gain yourself).
While open but disconnected, DeKrisp passes your raw mic through to the cable, so apps still hear you (you can turn this off).
Closing the window hides DeKrisp in the system tray; right-click the tray icon to quit.
**Start with Windows** has options to start hidden in the tray and to connect automatically.

## How it works

Discord's Phoenix client runs its audio in `discord_media_core.dll`, hosted by a small signed helper, `discord_media.exe`.
Phoenix and the helper talk over named pipes using CBOR messages.
DeKrisp starts its own renamed copy of that helper and sends it the same commands Phoenix does (choose input and output device, set the noise-suppression flags, start the mic-test loop-back).
Krisp only runs inside a program signed by Discord, so DeKrisp runs Discord's helper unmodified and never patches anything.
The engine files are copied to `%LOCALAPPDATA%\DeKrisp\engine` on your PC. They are not in this repository or in the installer.

## What is and is not included

- **Not included:** Discord's and Krisp's files, and VB-Cable.
- **Included in the release installer:** seven small UI icons and the app icon, taken from Discord's web client. They are Discord's artwork and are not covered by any licence from this project. The repository does not contain them; see `app/assets/icons/README.md`. DeKrisp runs without them, it just draws no icons.
- **Inter** (the font) is embedded under the SIL Open Font License; see `app/assets/fonts/Inter-LICENSE.txt`.

## Build from source

You need Rust (MSVC toolchain). To build the installer you also need [WiX Toolset 5](https://wixtoolset.org/) (`dotnet tool install --global wix --version 5.0.2`, then `wix extension add -g WixToolset.UI.wixext/5.0.2`).

```
cd app
powershell -File build.ps1          # builds app\target\release\dekrisp.exe
cd ..
powershell -File installer\build-msi.ps1   # builds dist\DeKrisp-<version>.msi
```

`app/build.ps1` has the Visual Studio library paths of one machine written into it; edit them (or run `cargo build --release` from a Developer Command Prompt).
`installer\build-msi.ps1` needs the icon files and `app-icon.png`/`app-icon.ico` in `app/assets`.
`app/src/bin/dekrisp-cli.rs` is a small command-line test tool for the engine host.

## Limits

- **Unsigned.** Windows warns about an unknown publisher. A real, own-name virtual microphone needs a driver signed through Microsoft, which costs money; see [docs/virtual-mic-and-installer.md](docs/virtual-mic-and-installer.md).
- **Tied to Discord's Phoenix engine.** A Discord update can change the engine's behaviour and break DeKrisp until it is updated.
- **Terms of Service.** Running Discord's software this way may go against Discord's Terms of Service. Use it at your own risk.
- **License:** none chosen yet.
