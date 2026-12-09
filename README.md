# Tacho-view

Desktop app (Windows, macOS) for reading tachograph `.ddd` files: driver card and vehicle unit downloads.
Private use; all data stays on the computer.

## What version 0.1 does

- Pick a folder (for example the Synology NAS share with the downloads). The app reads every `.ddd` file in it, including subfolders.
- Merges overlapping driver card downloads: one entry per day, the newest download wins.
- Driver switcher, overview, month calendar with driving time per day and week, 24 h day chart, vehicles used.
- Vehicle unit files are recognised but not shown yet.

Times are UTC, as the tachograph stores them.

## How it works

- `core/` – Rust library: reads the parser JSON, builds day segments, merges downloads. Tests: `cargo test --manifest-path core/Cargo.toml`.
- `src-tauri/` – Tauri 2 shell, one command `load_folder`.
- `src/` – React UI.
- Parsing is done by [tachoparser](https://github.com/traconiq/tachoparser) (AGPL-3.0), bundled as the `dddparser` sidecar. `scripts/build-dddparser.sh` builds it for a target.

## Development

```bash
npm install
scripts/build-dddparser.sh          # sidecar for this machine
npm run tauri dev
```

UI only, in a browser: write a `FolderData` JSON to `public/dev-data.json`
(`cargo run --manifest-path core/Cargo.toml --example load -- <folder> <dddparser> public/dev-data.json`), then `npm run dev`.

Never commit `.ddd` files or `public/dev-data.json`: they contain personal data. Both are in `.gitignore`.

## Installers

GitHub Actions (`.github/workflows/build.yml`) builds a Windows installer and macOS disk images (Apple Silicon and Intel) on every push to `main`.
Download them from the workflow run, section *Artifacts*.

The installers are not signed. First launch:
- Windows: "Windows protected your PC" → *More info* → *Run anyway*.
- macOS: right-click the app → *Open*, or run `xattr -cr "/Applications/Tacho Viewer.app"`.
