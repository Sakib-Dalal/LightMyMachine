# Light My Mac

A disk cleaner built for people who install things. It reads the caches your
package managers leave behind, groups every item by the tool that owns it, and
runs that tool's own clean command instead of deleting files behind its back.

Short name: `lmm`. Current release: **0.3.0**. macOS only, Apple silicon and Intel.

![Light My Mac interface](docs/screenshot.png)

## Install

One line, no sudo, no Homebrew:

```sh
curl -fsSL https://raw.githubusercontent.com/Sakib-Dalal/LightMyMac/main/install.sh | sh
```

The script downloads the release binary for your CPU and puts it in
`~/.local/bin`. If no release asset matches, it builds from source with cargo.

From source instead:

```sh
git clone https://github.com/Sakib-Dalal/LightMyMac.git
cd LightMyMac
cargo build --release
install -m 755 target/release/lightmymac ~/.local/bin/lightmymac
ln -sf lightmymac ~/.local/bin/lmm
```

`./build-universal.sh` produces one binary that runs on both CPU families.

## What it looks at

Nine sections, each with its own colour and its own list.

| Section | What it finds |
|---|---|
| Build Caches | npm, pnpm, yarn, bun, uv, pip, cargo caches. `node_modules` and virtualenvs per project |
| Toolchains | every installed package, one row each, with the manager's uninstall command |
| Containers | docker images, containers, volumes, build cache |
| AI & Data | ollama models, LM Studio, llama.cpp weights, ComfyUI checkpoints, HF hub, torch, whisper, vllm, mlx |
| Editors & IDEs | Xcode DerivedData, simulators, JetBrains, VS Code, Android SDK |
| System | logs, crash reports, iOS backups, update downloads, local snapshots |
| Large Files | files over 500 MB, anywhere in your home |
| Duplicates | same bytes, two places, found by hash |
| Memory | processes over 150 MB holding RAM, with pid and cpu |

## Deletion is per installer

Nothing gets one big "delete everything" button. Each tool gets its own
subsection with its command on the group header:

```
▾ npm         9.7 GB · 44 items   1 pm clean · 43 rm -rf
▾ uv          6.9 GB · 12 items   uv cache clean
▾ pip       674.9 MB ·  4 items   python3 -m pip cache purge
▾ cargo       1.4 GB ·  9 items   cargo cache clean --all
```

The mixed line is honest: that npm group holds one cache and forty-three
`node_modules` folders, so the header names both.

When you pick a manager-owned item, the tool runs the manager's command and
measures the path again. If the path did not shrink you get an error, not a
cheerful "done". A cache that moved under a new name is not a cache you freed.

## Memory

`lmm mem` lists what is actually holding RAM. Every row carries the pid, the cpu
figure and whether it can be stopped.

```
   ●    3.6 GB  strata                    pid 38400 | cpu 0.0% | stoppable
   ●  851.2 MB  Hermes Helper (Renderer)  pid 91957 | cpu 29.2% | system
   ●  428.6 MB  python3                   pid 54851 | cpu 1.6% | stoppable
```

`lmm mem --clean --yes` sends SIGTERM to the model servers and runtimes that
restart on demand, waits, and escalates to SIGKILL only if a process ignores
the polite request. Editors, terminals, browsers and anything the OS needs are
never picked automatically.

In the interface, `S` jumps to Memory, ticks the idle runners, and waits for
your confirmation before anything is signalled.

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

Colour turns off when stdout is not a terminal, or when `NO_COLOR` is set, so
logs and pipes stay clean.

## Keys

| Key | Action |
|---|---|
| `tab` `shift-tab` | next or previous section |
| `j` `k` arrows | move |
| `space` | pick a row, or every row in a group header |
| `enter` | fold or unfold a group |
| `d` | delete the picked rows |
| `s` / `S` | smart cache clean / smart memory clean |
| `A` / `C` | pick every row shown / clear the selection |
| `a` | show safe rows only |
| `o` | sort by size or by name |
| `L` / `D` | scan large files / duplicates |
| `r` | rescan everything |
| `?` | key map |
| `q` | leave, nothing deleted |

## Safety

- Caches and tool-managed data are removed outright. User files go to the Trash.
- One confirmation per batch, listing every command it will run.
- Privileged deletes go through the macOS authorisation dialog. No stored password.
- A delete that does not free space is reported as a failure.
- Memory stops send SIGTERM first. SIGKILL only after a three second wait.
- Nothing is uploaded. The tool reads your home folder and answers your terminal.

## Requirements

- macOS 12 or newer, Apple silicon or Intel
- No runtime dependencies. The binary links only system frameworks

## Releases

| Version | Date | Notes |
|---|---|---|
| 0.3.0 | 2026-12-09 | memory section, AI runner coverage, per-installer colours, `lmm mem`, curl installer |
| 0.2.0 | 2026-12-08 | renamed to lightmymac, sidebar theme, `lmm` CLI, 10 s scan |
| 0.1.0 | 2026-12-07 | first pass: caches, toolchains, containers, large files |

## Licence

MIT. See [LICENSE.md](LICENSE.md).
