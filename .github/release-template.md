# ⚡ KanosClient {{RELEASE_TAG}}

**A blazing-fast, lightweight, cross-platform native database client built with Tauri 2, Rust, and Svelte 5.**

---

### 📦 Platform Downloads

| Platform | Architecture | Installer Type | Package |
|---|---|---|---|
| **🍏 macOS** | Apple Silicon (M1/M2/M3/M4) | DMG Disk Image | `KanosClient_{{VERSION}}_macos-arm64.dmg` |
| **🪟 Windows** | 64-bit (x86_64) | Windows Installer (MSI) | `KanosClient_{{VERSION}}_windows-x64.msi` |
| **🪟 Windows** | 64-bit (x86_64) | Setup Executable (NSIS) | `KanosClient_{{VERSION}}_windows-x64_setup.exe` |
| **🪟 Windows** | ARM64 | Setup Executable (NSIS) | `KanosClient_{{VERSION}}_windows-arm64_setup.exe` |
| **🐧 Linux** | 64-bit (x86_64) | Debian / Ubuntu Package | `KanosClient_{{VERSION}}_linux-x64.deb` |
| **🐧 Linux** | 64-bit (x86_64) | RedHat / Fedora / RPM | `KanosClient_{{VERSION}}_linux-x64.rpm` |
| **🐧 Linux** | ARM64 (aarch64) | Debian / Ubuntu Package | `KanosClient_{{VERSION}}_linux-arm64.deb` |
| **🐧 Linux** | ARM64 (aarch64) | RedHat / Fedora / RPM | `KanosClient_{{VERSION}}_linux-arm64.rpm` |

---

### 🛡️ First-Time Installation Notes

> [!IMPORTANT]
> **macOS Gatekeeper Authorization**
> Because KanosClient is an open-source build without an Apple Developer ID certificate ($99/yr), macOS Gatekeeper may display:
> *"“KanosClient” is damaged and can’t be opened. You should move it to the Trash."*
>
> To authorize the app, open **Terminal** and run:
> ```bash
> xattr -cr /Applications/KanosClient.app
> ```
> *(Or right-click `KanosClient.app` in Finder, choose **Open**, and confirm **Open**).*

> [!NOTE]
> **Windows SmartScreen**
> If Windows SmartScreen displays *"Windows protected your PC"*, click **More info** → **Run anyway**.

---

### ✨ Highlights & Capabilities

- 🎨 **Unified Custom Title Bar**: Frameless CSD with Zed-style gesture handling (double-click to maximize/restore, smooth drag) and theme-reactive window controls.
- 🪟 **Multi-Window Support**: Open concurrent isolated database sessions in parallel windows (`Ctrl+Shift+N`).
- ⚡ **Native Performance**: Ultra-low memory footprint (~35–70 MB idle RAM), cold-starts in < 300 ms.
- 🔒 **Zero Plaintext Secrets**: Local SQLite app database (`app.db`) with strict filesystem permissions (`0o600` / `0o700`) and automatic credential redaction.
- 🎯 **Theme Engine**: 11 curated dark & light themes (One Dark Pro, Dracula, Nord, Catppuccin, GitHub Dark, etc.) with instant live CodeMirror 6 adaptation.
- 📋 **Full Context Menu Parity**: Rich right-click menus across data grids, column headers, sidebar entities, and query tabs.

---

### 📝 What's Changed
