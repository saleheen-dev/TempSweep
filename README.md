<div align="center">

# 🧹 TempSweep

**Windows temp & build-cache cleaner. 100% Rust. One portable `.exe`.**

<p>
  <img alt="Rust 100%" src="https://img.shields.io/badge/Rust-100%25-orange?logo=rust&logoColor=white">
  <img alt="Platform" src="https://img.shields.io/badge/Platform-Windows%2010%20%2F%2011-0078D6?logo=windows&logoColor=white">
  <img alt="License MIT" src="https://img.shields.io/badge/License-MIT-blue">
  <img alt="Latest release" src="https://img.shields.io/github/v/release/saleheen-dev/TempSweep?color=brightgreen">
  <img alt="Binary size" src="https://img.shields.io/badge/Binary-11%20MB-lightgrey">
  <img alt="No Electron" src="https://img.shields.io/badge/Electron-none-critical">
</p>

Finds tens of gigabytes of dev garbage — `%TEMP%`, `.gradle`, `.next`, `node_modules`, package stores —
and clears it in **milliseconds instead of minutes**.

<img src="docs/screenshot.png" width="820" alt="TempSweep">

</div>

---

- **Blazing fast.** A full sweep of 13 targets on a ~300 GB tree takes **219 ms**, not 4 minutes.
- **No Electron, no JavaScript, no webview.** Native `egui` window, one 11 MB exe, nothing to install.
- **Junction-safe by design.** It refuses to delete through symlinks, junctions, `.git`, system paths
  or your Documents — the exact way a "cache cleaner" wipes a codebase. Every guard has a test.
- **Per-target control.** Clean one row, clean everything, or dry-run and see the numbers first.
- **Free and open source** (MIT). No account, no telemetry, no paid tier.

> ⚠️ This tool **deletes files**. Read the [Safety model](#-safety-model) before your first real run,
> and do a dry run first. `node_modules` cleaning is off by default on purpose.

## 🤔 Why

Machines that run a lot of dev tooling accumulate pure garbage. One Android build leaves hundreds of
megabytes behind in `~/.gradle`, and that cache keeps growing with every dependency you add — build
the app a few times a day for a week and you have handed your SSD several gigabytes. Every Next.js or
Turborepo build writes a fresh `.next` / `.turbo`. Every branch gets its own `node_modules`. npm, pnpm
and uv each keep a store. And `%TEMP%` quietly collects a browser profile from every automation run.

Windows' own Disk Cleanup doesn't know any of it exists, and doing it by hand is one `robocopy` away
from deleting something you need.

TempSweep measures every known cache location in parallel, shows you the bytes, and removes exactly
the whitelisted paths — nothing else. Project build output (`app/build`, `dist`) is deliberately left
alone: clearing it only buys back a few GB in exchange for another full compile.

## ⚡ Performance

Measured on a real machine (13 targets, ~300 GB tree):

| | First implementation | Final |
|---|---:|---:|
| Full run | 229,222 ms | **219 ms** |
| `.next` discovery | 192,791 ms | **79 ms** |
| User Temp | 414 ms | **18 ms** |

Two things made the difference:

1. **`jwalk`** — parallel directory traversal instead of single-threaded `walkdir`.
2. **Explicit project roots** — never walk a whole drive hunting for `.next`. Whole-drive defaults
   take 2–3 minutes even with parallel traversal.

Deletions are collected per target and removed in parallel with **`rayon`**; locked files are counted
and skipped rather than aborting the run.

## 🧹 What it cleans

| Target | Default |
|---|---|
| User Temp (`%TEMP%`) | ✅ |
| Windows Temp | ✅ |
| `.gradle` cache | ✅ |
| npm cache (`_cacache`) | ✅ |
| pnpm store | ✅ |
| pnpm cache | ✅ |
| uv (Python) cache | ✅ |
| `~/.cache` (codex, opencode, huggingface) | ✅ |
| Browser caches (Chrome / Edge / Firefox) | ✅ |
| Crash dumps | ✅ |
| Recycle Bin | ✅ |
| Next.js `.next` caches | ✅ |
| Turborepo `.turbo` caches | ✅ |
| `node_modules` (all projects) | ⬜ off — destructive |

Every row is a checkbox. Nothing outside the whitelisted paths is ever touched.

## 💻 Install

Grab **`tempsweep.exe`** from the [latest release](https://github.com/saleheen-dev/TempSweep/releases/latest)
and run it. Nothing to install, no runtime.

> Windows SmartScreen will warn about an unknown publisher — the binary is not code-signed.
> *More info → Run anyway.*

<details>
<summary><b>Build from source</b></summary>

Requires Rust (stable, `x86_64-pc-windows-msvc`) + MSVC build tools + Windows SDK.

```bash
git clone https://github.com/saleheen-dev/TempSweep.git
cd TempSweep
cargo test          # 11 tests, including the junction guard
cargo build --release
# -> target/release/tempsweep.exe
```

The release profile uses `lto`, `codegen-units = 1`, `strip` and `panic = "abort"` for a small,
fast binary.

`cargo build` can eat several GB. To keep artefacts off `C:`, create a gitignored
`.cargo/config.toml`:

```toml
[build]
target-dir = "D:\\cargo-target\\tempsweep"   # any path you like
```

</details>

## ❓ Usage

```bash
tempsweep.exe                        # GUI
tempsweep.exe --silent               # clean all enabled targets, per-target summary
tempsweep.exe --list                 # list target ids, existence and enabled state
tempsweep.exe --clean <id>           # clean exactly one target (same as the row button)
tempsweep.exe --dry-run              # with --silent or --clean: report only, delete nothing
tempsweep.exe --print-config         # print resolved config path + loaded settings
```

```console
$ tempsweep.exe --list
ID               TARGET                                   EXISTS   ENABLED
------------------------------------------------------------------------------
user_temp        User Temp (%TEMP%)                       yes      yes
...
node_modules     node_modules (ALL projects)              yes      no

$ tempsweep.exe --clean pnpm_cache --dry-run
pnpm cache: 3523 files, 21.66 MB would be freed, 0 locked, 169 ms  [dry run]

$ tempsweep.exe --clean pnpm_cache
pnpm cache: 3522 files, 21.66 MB freed, 1 locked, 165 ms
```

`--silent` is what the scheduled task calls, and it doubles as an end-to-end smoke test.

## 🖥️ The app

- Live `C:` / `D:` usage bars, turning red past 95 %
- **Scan** — measure every enabled target in parallel
- **Clean Now** — delete all enabled targets; asks for confirmation above 5 GB
- **🧹 per row** — clean just that one target, leaving everything else untouched
- **Dry run** — report only, deletes nothing
- Per-target result: files, bytes, elapsed **ms**, locked count
- **Settings** — auto-clean interval, project roots, clean-on-start

## ⏰ Auto-clean

Two independent mechanisms, and both can be active:

| | Behaviour |
|---|---|
| In-app timer | Runs while the app is open, interval configurable (default 360 min) |
| Windows Task Scheduler | Runs even when the app is closed — task `TempSweep Auto Clean`, calls `--silent` |

Register / unregister from the app's **Settings** panel, or directly:

```bash
schtasks /Create /TN "TempSweep Auto Clean" /TR "\"C:\path\tempsweep.exe\" --silent" /SC MINUTE /MO 360 /F
schtasks /Delete /TN "TempSweep Auto Clean" /F
```

## ⚙️ Configuration

Stored as JSON at `%APPDATA%\tempsweep\tempsweep\config\config.json`:

```json
{
  "enabled": { "user_temp": true, "node_modules": false },
  "project_roots": ["D:\\Projects"],
  "custom_folders": [],
  "auto_enabled": true,
  "auto_interval_minutes": 360,
  "clean_on_start": true,
  "dry_run": false,
  "use_task_scheduler": true
}
```

## 🛡️ Safety model

TempSweep deletes files, so the guards are deliberately paranoid. **Every one of them has a test** —
including a real-junction test that asserts a linked project survives a clean.

**Hard refusals** — the cleaner will not run, and will not touch a path, when:

1. **Junctions / symlinks** — traversal never enters a reparse point, and a target that *is* one is
   refused outright. This is the classic way a "cache cleaner" wipes a codebase: a link inside
   `%TEMP%` or a package store pointing back into a project.
2. **Protected paths** — drive roots (`C:\`), `C:\Windows`, `C:\Program Files*`, `C:\ProgramData`,
   `C:\Recovery`, `C:\System Volume Information`, anything inside `.git`, the user profile root
   itself, and `Documents` / `Desktop` / `Downloads` / `Pictures` / `Videos` / `Music` / `OneDrive`.
3. **Over-broad project roots** — a drive root, a protected path, or the whole user profile is
   rejected as a search root instead of being scanned.
4. **Path escape** — every entry is normalised (`..` resolved) and re-checked to be strictly inside
   the target directory before deletion.

**Structure validation** — a directory named like a build artefact is only removed when it really
looks like one:

| Folder | Required |
|---|---|
| `node_modules` | parent has `package.json` **and** the folder has a lockfile / `.pnpm` / contents |
| `.next`, `.turbo`, `.nuxt`, `dist`, `build` | parent has `package.json` |

A random folder that happens to be called `node_modules` is ignored.

**Other behaviour**

- Locked / in-use files are counted as *skipped* and reported, never forced
- Dry-run switch and a >5 GB confirmation dialog before any large delete
- `node_modules` is opt-in and flagged as destructive
- Only whitelisted target paths — there is no arbitrary "delete this folder" input

<details>
<summary><b>The 11 tests</b></summary>

| Test | Asserts |
|---|---|
| `purge_never_follows_junction` | creates a real junction to a "victim" project; victim files survive |
| `purge_refuses_protected_paths` | `C:\Windows` is refused |
| `refuses_drive_root` | `C:\` is not accepted as a project root |
| `ignores_artefacts_without_a_project` | a decoy `node_modules` with no `package.json` is ignored |
| `parent_dir_cannot_escape` | `..\..\Windows\System32` cannot escape the root |
| `protects_system_and_home` | system dirs, `.git`, profile root |
| `rejects_wide_roots` | drive roots and system paths |
| `inside_checks` | prefix-safe containment: `D:\Projectsx` is not inside `D:\Projects` |
| `purge_dry_run_deletes_nothing` | dry run is read-only |
| `purge_deletes_normal_tree` | normal cleanup still works |
| `finds_named_dirs_under_root` | real build caches are found; decoys are not |

</details>

## 🗂️ Layout

```
src/
├── main.rs      UI, app loop (eframe 0.37), CLI entry points
├── targets.rs   target definitions + browser cache discovery
├── scanner.rs   parallel size measurement, .next/.turbo/node_modules discovery
├── cleaner.rs   parallel deletion, recycle bin, disk usage
├── safety.rs    junction, protected-path and containment guards
├── config.rs    settings load/save, default project roots
└── schedule.rs  Windows Task Scheduler integration
```

## 📄 License

MIT — see [LICENSE](LICENSE).

<div align="center">

Built with ❤︎ in Rust · [Issues](https://github.com/saleheen-dev/TempSweep/issues) · [Releases](https://github.com/saleheen-dev/TempSweep/releases)

</div>
