# Find

Local file and Start menu search for Windows. Rust and SQLite index with a compact PowerShell / Windows Forms launcher.

> **Downloads paused.** Microsoft Defender quarantined a download of Find-Setup.exe as Trojan:Win32/Sabsik.EN.A!ml before the 0.4.2 upload. Both preview installers are withheld pending review. Keep protection enabled and do not restore quarantined files. GitHub update checks cannot retrieve a package during this pause.

## 0.5.2 source preview

Setup starts the resident HUD in the background after installation or upgrade. Login startup is optional and still requires Windows approval. Press Esc to hide the HUD while indexing continues. Quit stops the workers. New installs index names by default. Choose trusted sources and opt into content and OCR from settings. This is a per-session application.

On Windows, tests/background.ps1 exercises the release worker without a visible window, using a generated image, an isolated catalog and the local Windows OCR language pack.

## 0.5.1 extension filters

In the desktop search bar, type .exe to list executable filenames only. A text file mentioning .exe or a file named program.exe.txt is excluded. Extension matching ignores case. Use .jpg .jpeg for either suffix, holiday .jpg to narrow a search, or .tar.gz for a compound suffix. A single unprefixed word matching an indexed extension also filters by type. Quote it ("log") for a word search.

## 0.5.0 settings

This revision is for source review. No binary release is available. The updater requires an enrolled Authenticode signer. No signer has been enrolled.

Open the gear menu and select Sources, OCR and index. The detailed configuration currently uses Romanian labels.

- **Surse** selects drives or folders. Select a row to inherit the global policy, restrict it to names, or allow text without OCR. Restrictions never enable content globally. Selecting a nested folder replaces the parent selection.
- **Conținut și OCR** controls document text, OCR engine, images, PDF page budget and size limits.
- **Excluderi** accepts literal folder names and file extensions. Names-only directories still appear in search.
- **Index și consum** controls local storage, live monitoring and pacing. Fast has no extra delay. Balanced waits 3 ms and Eco 16 ms per 32 entries. Eco also requests idle worker priority. These are pacing options, not hard CPU limits.

Pause or resume from the gear or tray menu. Pause is session-only and cooperative. An extraction in progress may finish first. The live panel reports progress and OCR yield. ETA requires an earlier full pass. Changing the index location leaves the previous catalog on disk. Existing files in old indexes may contain private text.

The compact HUD uses a pill-shaped window and a distinct rounded input field. The expanded HUD keeps rounded corners.

Windows x64 preview. Requires PowerShell 7 in Program Files. Unsigned installer. Find runs elevated and requests UAC on launch. Login startup is optional. New installs index local fixed drive names by default. Windows OCR only in this build. Upgrading a private build with optional Tesseract replaces that component. Back up your settings before upgrading.

Install [PowerShell 7](https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-windows) first. Run setup, start Find and use **Ctrl + Alt + F** or the tray icon. Type to search. Expand the bar to combine Apps, Names & paths, and Contents. Apps come from the Start menu. Enable content indexing for your selected folder before searching inside documents. Right-click the column header to choose visible fields. Windows controls tray overflow placement.

The local catalog can contain sensitive paths and extracted text. Use only on trusted devices and with trusted documents. Search coverage depends on permissions, exclusions, extraction limits and installed OCR languages. Initial indexing can take time. No production NAS or Linux desktop support claimed.

## Updates

Choose Check for updates (GitHub) in the HUD settings. This contacts GitHub on demand, includes previews and requires confirmation before downloading. Find checks the repository URL, GitHub asset SHA-256, product and version before starting setup. The digest does not replace publisher code signing. Local updates remain available.

## Build on Windows x64

Use Rust stable MSVC, Visual Studio C++ build tools, .NET Framework 4.x and PowerShell 7.

    cargo build --locked --release -j 1
    pwsh -NoProfile -File packaging/build.ps1 -Release
    pwsh -NoProfile -File tests/install-check.ps1

Output is target/Find-Setup.exe. The installer check uses a temporary installation with simulated login registration and process shutdown. The development packaging mode without -Release requires separately supplied OCR assets.

## Licensing

Find is MIT licensed. Adapted fuzzy matching from [Anything](https://github.com/prash-p/anything) retains its MIT notice in LICENSE-Anything.txt. See THIRD-PARTY-NOTICES.txt for dependency licenses. No Everything engine or external model weights are bundled.
