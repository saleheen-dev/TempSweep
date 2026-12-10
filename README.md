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

Frees anywhere from a few MB to tens of GB — `%TEMP%`, `.gradle`, `.next`, `node_modules`, package
stores — depending on how much build history the machine is carrying.

<img src="docs/screenshot.png" width="820" alt="TempSweep">

<sub>Above: a clean of 89.33 MB in 330 ms. A scan of the same tree takes ~219 ms; an actual delete takes ~2 s.</sub>

</div>

---

- **Fast scan.** Measuring all 13 targets on a ~300 GB tree takes **219 ms**. An actual delete of
  everything it found runs around **2 s** — they are different operations and the numbers below are
  labelled accordingly.
- **No Electron, no JavaScript, no webview.** One 11 MB exe, nothing to install. (`egui` draws its own
  widgets — it is not Win32/WinUI. See [limitations](#-known-limitations).)
- **Junction-safe by design.** It refuses to delete through symlinks, junctions, `.git`, system paths
  or your Documents. A `robocopy` purge without `/xj` is how four of my own repos got emptied — that is
  the specific failure this is built against. Every guard has a test.
- **Per-target control.** Clean one row, clean everything, or dry-run and see the numbers first.
- **Free and open source** (MIT). No account, no telemetry, no paid tier.

> ⚠️ This tool **deletes files**. Read the [Safety model](#-safety-model) before your first real run,
> and do a dry run first. **Nothing is deleted by default** — every target starts unticked and
> auto-clean is off until you enable it.

## 🤔 Why

Machines that run a lot of dev tooling accumulate pure garbage. One Android build leaves hundreds of
megabytes behind in `~/.gradle`, and that cache keeps growing with every dependency you add — build
the app a few times a day for a week and you have handed your SSD several gigabytes. Every Next.js or
Turborepo build writes a fresh `.next` / `.turbo`. Every branch gets its own `node_modules`. npm, pnpm
and uv each keep a store. And `%TEMP%` quietly collects a browser profile from every automation run.

Windows' own Disk Cleanup does clear `%TEMP%` and the Recycle Bin — but it has no idea what `.gradle`,
`.next`, `.turbo` or `node_modules` are, and it won't tell you what each one costs. Doing it by hand is
one `robocopy` away from deleting something you need.

TempSweep measures every known cache location in parallel, shows you the bytes, and removes exactly
the whitelisted paths — nothing else. Project build output (`app/build`, `dist`) is deliberately left
alone: clearing it only buys back a few GB in exchange for another full compile.

## ⚡ Performance

Measured on one machine (13 targets, ~300 GB tree). The baseline is **my own first version**, not
another tool — the point is what made the difference, not a competitive benchmark.

| Operation | First implementation | Final |
| --- | ---: | ---: |
| Scan, all 13 targets | 229,222 ms | **219 ms** |
| `.next` discovery | 192,791 ms | **79 ms** |
| User Temp scan | 414 ms | **18 ms** |
| Actual delete (789 MB across 13 targets) | — | **2,122 ms** |

"Scan" means enumeration and sizing only. Deleting is a separate pass, measured separately — a scan of
a 300 GB tree and a clean of 89 MB are not comparable numbers.

Two things made the difference:

1. **`jwalk`** — parallel directory traversal instead of single-threaded `walkdir`.
2. **Explicit project roots** — never walk a whole drive hunting for `.next`. Whole-drive defaults
   take 2–3 minutes even with parallel traversal.

Deletions are collected per target and removed in parallel with **`rayon`**; locked files are counted
and skipped rather than aborting the run.

## 🧹 What it cleans

| Target | Destructive? |
| --- | --- |
| User Temp (`%TEMP%`) | — |
| Windows Temp | — |
| `.gradle` cache | — |
| npm cache (`_cacache`) | — |
| pnpm store | — |
| pnpm cache | — |
| uv (Python) cache | — |
| `~/.cache` (codex, opencode, huggingface) | — |
| Browser caches (Chrome / Edge / Firefox) | — |
| Crash dumps | — |
| Recycle Bin | ⚠️ destroys files you may still want back |
| Next.js `.next` caches | — |
| Turborepo `.turbo` caches | — |
| `node_modules` (all projects) | ⚠️ reinstall needed |

**Every target starts unticked.** Nothing is scanned, cleaned or auto-cleaned until you tick it.
The ticked rows are exactly what `Clean Now`, the in-app timer and the scheduled task will delete —
and the Auto-clean settings section lists them by name. Nothing outside the whitelisted paths is
ever touched.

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
tempsweep.exe --silent               # what the scheduled task runs; no-op unless auto-clean is enabled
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

`--silent` is what the scheduled task calls. It refuses to delete anything unless auto-clean is
enabled in the settings, so a leftover task can never clean silently behind your back.

## 🖥️ The app

- Live `C:` / `D:` usage bars, turning red past 95 %
- **Scan** — measure every enabled target in parallel
- **Clean Now** — delete all enabled targets; asks for confirmation above 5 GB
- **🧹 per row** — clean just that one target, leaving everything else untouched
- **Dry run** — report only, deletes nothing
- Per-target result: files, bytes, elapsed **ms**, locked count
- **Settings** — auto-clean interval, project roots, clean-on-start

## ⏰ Auto-clean

**Auto-clean is off by default.** A fresh install never deletes anything on its own — you opt in
with the **Auto-clean** checkbox in Settings, and the panel then lists by name exactly which ticked
targets it will delete. Turning the checkbox off unregisters the scheduled task.

| | Behaviour |
| --- | --- |
| In-app timer | Runs while the app is open, interval configurable (default 360 min) |
| Windows Task Scheduler | Runs even when the app is closed — task `TempSweep Auto Clean`, calls `--silent` |

Both mechanisms only exist while auto-clean is enabled; `--silent` itself is a no-op unless
auto-clean is on. Register / unregister from the app's **Settings** panel, or directly:

```bash
schtasks /Create /TN "TempSweep Auto Clean" /TR "\"C:\path\tempsweep.exe\" --silent" /SC MINUTE /MO 360 /F
schtasks /Delete /TN "TempSweep Auto Clean" /F
```

## ⚙️ Configuration

Stored as JSON at `%APPDATA%\tempsweep\tempsweep\config\config.json`:

```json
{
  "enabled": { "user_temp": false, "gradle": false, "node_modules": false },
  "project_roots": ["D:\\Projects"],
  "custom_folders": [],
  "auto_enabled": false,
  "auto_interval_minutes": 360,
  "clean_on_start": false,
  "dry_run": false,
  "use_task_scheduler": true
}
```

## 🛡️ Safety model

TempSweep deletes files, so the guards are deliberately paranoid. **Every one of them has a test** —
including a real-junction test that asserts a linked project survives a clean.

**Hard refusals** — the cleaner will not run, and will not touch a path, when:

1. **Junctions / symlinks** — traversal never enters a reparse point, and a target that *is* one is
   refused outright. A link inside `%TEMP%` or a package store pointing back into a project is exactly
   how my own `robocopy` purge without `/xj` emptied four repos — no commercial cleaner required.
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
| --- | --- |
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
| --- | --- |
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
├── config.rs    settings load/save (project roots start empty, added by the user)
└── schedule.rs  Windows Task Scheduler integration
```

## ⚠️ Known limitations

- **The GUI is not native Win32/WinUI.** `egui` draws its own widgets, so it does not inherit Windows
  theming, high-contrast mode, or full IME behaviour the way a native control would. It is small and
  portable, not native-looking.
- **Unsigned binary.** SmartScreen will warn — there is no code-signing certificate behind this.
- **Windows only, tested on Windows 11 only.** Nothing in the code is Win11-specific, but that is the
  only OS it has actually run on.
- **Emulator AVDs, the Android SDK and IDE caches are not touched.** An AVD is 20+ GB, and deleting it
  costs you the installed apps and your login state. That is not cache cleanup.
- **Docker / WSL disk images are not touched.** They need `diskpart` compaction, not file deletion —
  a `.vhdx` does not shrink just because you delete files inside it.
- **Project build output (`app/build`, `dist`) is not touched**, for the same reason.
- **How much it finds depends entirely on the machine.** A fresh install may find almost nothing; a
  machine that has run Android and Node builds for a year can find tens of GB. The screenshot above is
  a real 89 MB run, not a best case.
- **`node_modules` cleaning is opt-in** and off by default.

## 🧑‍💻 How this was built

**Vibecoded.** An AI coding agent wrote most of the code; I directed the work and reviewed it.

What I actually controlled: the scope, the safety model, and the verification. Every guard in the
[safety model](#-safety-model) is covered by a test — including one that creates a real junction to a
"victim" project and asserts it survives a clean. The junction, protected-path and path-escape
behaviour was checked against real file trees before release, not only in unit tests.

Saying this up front, because the alternative — letting someone dig it out of the commit history — is
worse for everyone involved.

## 📄 License

MIT — see [LICENSE](LICENSE).

<div align="center">

Built with ❤︎ in Rust · [Issues](https://github.com/saleheen-dev/TempSweep/issues) · [Releases](https://github.com/saleheen-dev/TempSweep/releases)

</div>
