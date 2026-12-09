# LightMyMachine

A cleaner for the laptop you actually work on. It reads the caches, old
runtimes and model weights that pile up while you build things, groups them by
the tool that owns them, and then runs that tool's own clean command. Nothing
gets deleted behind a package manager's back.

Short name: `lmm`. Current release: **0.4.0**. macOS, Linux and Windows, on
both arm64 and x86_64.

![LightMyMachine interface](docs/screenshot.png)

## Install

macOS and Linux:

```sh
curl -fsSL https://raw.githubusercontent.com/Sakib-Dalal/LightMyMachine/main/install.sh | sh
```

Windows, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/Sakib-Dalal/LightMyMachine/main/install.ps1 | iex
```

Both scripts grab the release for your OS and CPU and drop it in a user folder,
so nothing needs sudo or an admin prompt. If there is no build for your chip,
the script falls back to `cargo build --release` and installs that.

From source, if you prefer:

```sh
git clone https://github.com/Sakib-Dalal/LightMyMachine.git
cd LightMyMachine
cargo build --release
```

The binary lands in `target/release/lightmymachine`. Copy it somewhere on your
PATH and add `lmm` as a symlink if you want the short name.

Release builds exist for six targets, all built by GitHub Actions on a tag:

| OS | CPU | Target |
|---|---|---|
| macOS | Apple silicon | `aarch64-apple-darwin` |
| macOS | Intel | `x86_64-apple-darwin` |
| Linux | arm64 | `aarch64-unknown-linux-gnu` and `-musl` |
| Linux | x86_64 | `x86_64-unknown-linux-gnu` and `-musl` |
| Windows | arm64 | `aarch64-pc-windows-msvc` |
| Windows | x86_64 | `x86_64-pc-windows-msvc` |

The musl builds are static, so they run on any distro. `./build-universal.sh`
still makes a single fat binary on a mac for local use.

## What it looks at

Thirteen sections, split into two zones. Storage on top, memory underneath.
Each section owns a colour so you can find it without reading.

| Section | What it finds |
|---|---|
| Build Caches | npm, pnpm, yarn, bun, uv, pip, cargo, go, gradle caches. `node_modules` and virtualenvs per project |
| Toolchains | installed packages, one row each, with the manager's own uninstall line |
| Containers | docker images, containers, volumes, build cache |
| AI & Data | ollama models, LM Studio, llama.cpp, ComfyUI, HF hub, torch, whisper, vllm, mlx, strata model stores |
| Editors & IDEs | Xcode DerivedData, simulators, JetBrains, VS Code, Android SDK |
| Apps & Tools | installed applications with their bundle size, plus app leftovers |
| System | logs, crash reports, phone backups, update downloads, local snapshots |
| Large Files | files over 500 MB, anywhere in your home |
| Duplicates | same bytes in two places, found by hash |
| Versions | old nvm, pyenv, rustup, sdkman and asdf versions, plus shadowed binaries in PATH |
| Memory | processes holding RAM, with pid and cpu |
| GPU & VRAM | what the GPU is being asked to hold |
| Speed Up | cpu and memory hogs that restart on demand |

## Old versions and shadowed binaries

Version managers keep every runtime you ever installed. `e` opens the Versions
section, which walks `~/.nvm/versions/node`, `~/.pyenv/versions`,
`~/.rustup/toolchains`, sdkman and asdf. It keeps the newest of each and lists
the older ones with the manager's own uninstall command:

```
▾ nvm            1.1 GB ·  4 items   nvm uninstall 18.19.0
▾ rustup         2.7 GB ·  3 items   rustup toolchain uninstall 1.79.0
```

The same section lists binaries in your PATH that a later install shadows. Those
are symlinks in a manager's `bin`, and the row tells you which install owns them.

## Deletion is per installer

There is no delete-everything button. Each tool gets its own subsection with its
command printed on the group header:

```
▾ npm         9.7 GB · 44 items   1 pm clean · 43 rm -rf
▾ uv          6.9 GB · 12 items   uv cache clean
▾ pip       674.9 MB ·  4 items   python3 -m pip cache purge
▾ cargo       1.4 GB ·  9 items   cargo cache clean --all
```

That npm line is honest rather than tidy: the group holds one cache and
forty-three `node_modules` folders, so the header names both kinds of work.

Pick a manager-owned row and the tool runs the manager's command, then measures
the path again. If the path did not shrink you get an error instead of a
cheerful "done". A cache that moved under a new name is not space you freed.

## Deleting without freezing

Deletion used to run inside the key handler, which meant one large tree could
stall the whole screen. It now runs on its own thread and reports progress:

```
deleting 7/12 · node_modules/react-scripts
```

Plain file removals go through a parallel pool, admin and package-manager work
stays one command at a time because those need a dialog or a lock. Ten thousand
small files clear in about 0.3 s on APFS. Row indexing was quadratic before this
release, which is the reason long lists stuttered while scanning; it is a hash
lookup now.

## More info on any row

`i` opens a card for whatever the cursor is on: size, path, what deleting it
would run, the risk level, and which manager owns it. No guessing from a
truncated label.

## Stopping model runtimes

`R` picks every running inference server it can see: ollama, LM Studio,
llama.cpp, mlx, vllm, ComfyUI and strata. It sends SIGTERM, waits, and only
escalates to SIGKILL if the process ignores the polite request. Anything the OS
or your editor needs is never picked.

From the command line, `lmm mem --clean --yes` does the same for the processes
that restart on demand.

## Smart clean

`s` picks the low risk caches only, the ones every tool rebuilds on demand. `S`
does the memory version. Neither touches project files or personal documents.

## Command line

```sh
lmm                 # full screen interface
lmm scan            # grouped report, one line per tool
lmm scan --json     # same data as JSON
lmm clean --dry     # print every command, run nothing
lmm clean --safe    # low risk only, one prompt
lmm clean --safe --yes
lmm mem             # RAM hogs
lmm mem --clean     # stop idle runners
lmm version
lmm help
```

Colour turns off when stdout is not a terminal or `NO_COLOR` is set, so logs and
pipes stay clean. On Windows, colour works in Windows Terminal and in cmd.

## Keys

| Key | Action |
|---|---|
| `tab` `shift-tab` | next or previous section |
| `j` `k` arrows | move |
| `space` | pick a row, or every row in a group header |
| `enter` | fold or unfold a group |
| `d` | delete the picked rows |
| `i` | info on the row under the cursor |
| `s` / `S` | smart cache clean / smart memory clean |
| `A` / `C` | pick every row shown / clear the selection |
| `a` | show safe rows only |
| `o` | sort by size or by name |
| `L` / `D` | scan large files / duplicates |
| `e` | old versions and shadowed binaries |
| `u` / `f` / `v` | apps, speed up, gpu |
| `R` | pick every running model runtime |
| `r` | rescan everything |
| `m` | menu |
| `?` | key map |
| `q` | leave, nothing deleted |

## Motion, kept quiet

The interface redraws eight times a second while a scan runs and twice a second
when it is idle. Earlier builds redrew at thirty frames a second with a
different spinner per section, which cost battery for no information. There is
one small braille spinner now, and section colour does the differentiating. A
page still measuring shows that spinner where the size would be, never a zero.

## Safety

- Caches and tool-managed data are removed outright. Personal files go to the Trash.
- One confirmation per batch, listing every command it will run.
- Privileged deletes go through the OS dialog: `osascript` on macOS, `pkexec` or
  `sudo` on Linux, an elevated prompt on Windows. No stored password.
- A delete that does not free space is reported as a failure.
- Memory stops send SIGTERM first. SIGKILL only after a wait.
- Nothing is uploaded. The tool reads your home folder and answers your terminal.

## Requirements

- macOS 12 or newer, a modern Linux distro, or Windows 10 or newer
- Both arm64 and x86_64 on each
- No runtime dependencies. The binary links only the system libraries

## Screenshots

| | |
|---|---|
| ![Build caches](docs/screenshot.png) | ![Installed apps](docs/screenshot-apps.png) |
| ![Memory](docs/screenshot-memory.png) | ![GPU](docs/screenshot-gpu.png) |
| ![Old versions](docs/screenshot-versions.png) | ![Speed up](docs/screenshot-speed.png) |

## Releases

| Version | Date | Notes |
|---|---|---|
| 0.4.0 | 2026-12-09 | renamed to LightMyMachine, Linux and Windows support, versions section, stop runtimes, info key, parallel background deletes, six release targets |
| 0.3.0 | 2026-12-09 | memory section, AI runner coverage, per-installer colours, `lmm mem`, curl installer |
| 0.2.0 | 2026-12-08 | renamed to lightmymac, sidebar theme, `lmm` CLI, 10 s scan |
| 0.1.0 | 2026-12-07 | first pass: caches, toolchains, containers, large files |

## Licence

MIT. See [LICENSE.md](LICENSE.md).
