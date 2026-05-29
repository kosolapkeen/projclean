# projclean

> Find and delete build artifacts & dependency folders eating your disk space.

A fast, interactive CLI utility that scans your projects and finds junk folders left behind by package managers and build tools: `node_modules`, `target`, `.venv`, `__pycache__`, build caches and more. Shows you exactly how much space each folder takes, lets you select what to delete — and never touches system directories.

Inspired by [npkill](https://github.com/voidcosmos/npkill), but covers every language at once.

---

## Features

- **Live TUI** — folders appear in the list as they are found, no waiting for the full scan
- **Safe by default** — never touches `AppData`, `.cargo`, `.claude`, `.gemini`, `.npm`, `site-packages` or other system directories
- **Context-aware** — `target` is only flagged if a `Cargo.toml` is nearby; `venv` only if a Python project file exists; `dist`/`build` only if a `package.json` is present — no false positives
- **Multi-select** — mark individual folders with `Space`, select all with `a`, delete with `d`
- Sort by size, filter by minimum size
- Plain text mode for scripting / CI

---

## What it finds

| Category   | Folders |
|------------|---------|
| Node       | `node_modules` |
| Python     | `.venv`, `venv`, `__pycache__`, `.pytest_cache`, `.mypy_cache`, `.ruff_cache` |
| Rust/Java  | `target` (only next to `Cargo.toml` / `pom.xml`) |
| Build      | `.next`, `.nuxt`, `.turbo`, `.parcel-cache`, `.gradle`, `dist`, `build` (only next to project files) |

**Never scanned:** `AppData`, `.cargo`, `.claude`, `.gemini`, `.npm`, `.git`, `scoop`, `site-packages`

---

## Installation

### Pre-built binary (Windows)

Download `projclean.exe` from the [Releases](../../releases) page and place it somewhere in your `PATH`.

### Build from source

Requires [Rust](https://rustup.rs) 1.70+.

```sh
git clone https://github.com/your-username/projclean
cd projclean
cargo build --release
# binary: target/release/projclean (or projclean.exe on Windows)
```

---

## Usage

```sh
# Scan entire user profile (the easiest way — works from anywhere)
cleanall

# Scan a specific path
projclean ~/projects

# Only show folders larger than 100 MB
projclean ~/projects --min-size 100
cleanall --min-size 100

# Plain text output (no TUI) — useful for scripts
projclean ~/projects --plain

# Plain text + delete (asks for confirmation)
projclean ~/projects --plain --delete

# Plain text + delete without confirmation
projclean ~/projects --plain --delete -y
```

### `cleanall` shortcut (Windows)

`cleanall` is a one-word command that scans your entire user profile (`%USERPROFILE%`). All flags are forwarded to `projclean`:

```sh
cleanall                  # TUI scan of the whole profile
cleanall --min-size 100   # only show folders ≥ 100 MB
cleanall --plain          # plain text output
```

> Safe to run: `AppData`, `.cargo`, `.claude`, `.gemini`, `.npm` and other system directories are automatically excluded.

---

## TUI Controls

| Key | Action |
|-----|--------|
| `↑` `↓` / `k` `j` | Move cursor |
| `Space` | Toggle mark on current item |
| `a` | Toggle mark on all items |
| `d` / `Enter` | Delete marked items (or current if none marked) |
| `q` / `Esc` | Quit |

Deletion always shows a confirmation dialog before removing anything.

---

## Plain text output

```
    SIZE       TYPE        PATH
------------------------------------------------------------
    7.6 MB  Rust/Java   rustapp/target
    2.9 MB  Node        web/node_modules
  117.2 KB  Python      py/__pycache__
------------------------------------------------------------
Found: 3 folders, total 10.6 MB
```

---

## License

MIT
