# BolPOS native apps (Rust)

The desktop version of BolPOS, built with Rust, Tauri 2 and Leptos in the Marigold design. Billing is the first app. The web app in the repository root still works and is not changed by anything here.

| Folder | What it is |
|---|---|
| `crates/types` | Data shared by the core and the screens. Money is whole paise |
| `crates/core` | The rules and the SQLite database: orders, GST, KOT, payments, stock, typed orders. No screen code |
| `billing/ui` | The billing screen, in Leptos |
| `billing/src-tauri` | The app window. It passes each tap to the core |

## Run it on Linux
1. Install the [Tauri system packages](https://v2.tauri.app/start/prerequisites/) and Rust.
2. Once: `rustup target add wasm32-unknown-unknown` and `cargo install --locked trunk tauri-cli`.
3. From `native/billing/src-tauri`: `cargo tauri dev` to try it, or `cargo tauri build --bundles deb` for an installer.
4. Tests, from `native`: `cargo test`.

On a Raspberry Pi use a 64-bit system and build on the Pi itself. This has not been tried yet.

## Windows
Every pull request that touches `native` builds a Windows installer. Open the run of "Windows billing app" on the Actions page and download `bolpos-billing-windows`. Data is kept in `%APPDATA%\in.bolpos.billing\bolpos.db`. The installer is not signed, so Windows shows a warning the first time.

## What billing does
- Tables and numbered takeaways, menu by category, + and − on each line.
- GST split into CGST and SGST, menu prices with or without GST, round-off to the rupee.
- KOT holds only what changed. Plates removed after a KOT go out as CANCEL lines and stay on record.
- Cash, UPI (QR with the exact amount) and card, each with a confirm step. Staff still check that UPI money has arrived.
- Paying takes the recipe quantities out of stock and names what is running low.
- Typed orders in English, Hinglish or Hindi: `table 4 do masala chai, 1 sandwich`, `parcel 2 samose`, `टेबल 4 पर दो चाय`. If one word is not understood, nothing is added.
- Every tap is saved at once, so open orders come back after a crash or power cut. The file is `~/.local/share/in.bolpos.billing/bolpos.db`.

## Not here yet
- Voice. Linux webviews have no speech recognition, so the app needs its own engine. It will call the same function as typed orders.
- Editing the menu. A new install starts with a sample menu, recipes and stock.
- Discount, split payment, khata, refunds, shifts, bill reprint, and importing data from the web app.
- Kitchen, stock and report screens, sync with other devices, and the Partner, staff, manager and owner apps.
- Direct thermal printing. Print opens the system print dialog.
