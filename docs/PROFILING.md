# Profiling Guide

## jemalloc Allocator

plentysound can optionally use [jemalloc](https://jemalloc.net/) as its memory allocator for better multi-threaded allocation performance. This is controlled by Cargo feature flags:

| Feature | What it does |
|---|---|
| `jemalloc` | Use jemalloc as the global allocator (runtime perf benefit) |
| `jemalloc-prof` | jemalloc + on-demand heap profiling via SIGUSR1 |

### Building

**With cargo (developers):**

```bash
# Performance-enhanced build (jemalloc allocator, no profiling)
cargo build --release --features jemalloc -p plentysound

# Profiling build (jemalloc + heap dump support)
# Requires nix develop for the profiling-enabled jemalloc library
nix develop
cargo build --features jemalloc-prof -p plentysound
```

**With nix (all distribution packages):**

All nix-built packages (`nix build`, deb, rpm, aur) include jemalloc by default, statically linked. No extra flags needed:

```bash
nix build                          # default package with jemalloc
nix build .#plentysound-full       # full package with jemalloc + transcriber
```

To build without jemalloc via nix:

```bash
nix build --override-input ... # override enableJemalloc in commonPkgArgs
```

**For end users building from source with cargo:**

```bash
cargo build --release --features jemalloc -p plentysound
```

This requires jemalloc development headers on your system:
- Debian/Ubuntu: `sudo apt install libjemalloc-dev`
- Fedora: `sudo dnf install jemalloc-devel`
- Arch: `sudo pacman -S jemalloc`

Or use `nix develop` which provides everything automatically.

---

## Heap Profiling with jemalloc

The daemon supports heap profiling via the `jemalloc-prof` feature flag. This enables on-demand heap snapshots without stopping the daemon.

### Setup

Build with profiling support (must be inside `nix develop` for the profiling-enabled jemalloc):

```bash
nix develop
cargo build --features jemalloc-prof -p plentysound
```

### Running

Start the daemon with jemalloc profiling activated:

```bash
_RJEM_MALLOC_CONF="prof:true,prof_active:true,lg_prof_sample:17" ./target/debug/plentysound daemon
```

| Parameter | Description |
|---|---|
| `prof:true` | Enable profiling support |
| `prof_active:true` | Start profiling immediately |
| `lg_prof_sample:17` | Sample every ~128KB allocation (2^17 bytes). Lower = more detail, more overhead |

### Capturing Heap Snapshots

Send `SIGUSR1` to the daemon to dump a heap profile:

```bash
kill -USR1 $(pgrep -f "plentysound daemon")
```

Profiles are written to `/tmp/plentysound-heap-{N}.prof` (incrementing counter).

**Recommended workflow:**

1. Start the daemon with profiling
2. `kill -USR1 ...` -- capture baseline
3. Exercise the workload (play songs, etc.)
4. `kill -USR1 ...` -- capture after workload

### Analysis

**Text report** (top allocators):

```bash
jeprof --text ./target/debug/plentysound /tmp/plentysound-heap-1.prof
```

**Diff report** (what grew between two snapshots):

```bash
jeprof --text --base=/tmp/plentysound-heap-0.prof ./target/debug/plentysound /tmp/plentysound-heap-1.prof
```

**SVG call graph** with memory labels (via pprof):

```bash
pprof -svg -inuse_space ./target/debug/plentysound /tmp/plentysound-heap-1.prof > heap.svg
```

**Generate all flamegraphs** (baseline, after):

```bash
nix develop --command ./scripts/gen-heap-flamegraphs.sh \
  /tmp/plentysound-heap-baseline.prof \
  /tmp/plentysound-heap-after.prof
```

All profiling tools (`jeprof`, `pprof`, `inferno`, `graphviz`, `binutils`) are available inside `nix develop`.

### Implementation Details

- `main.rs`: Sets `tikv_jemallocator::Jemalloc` as the global allocator when the `jemalloc` feature is enabled (activated by both `jemalloc` and `jemalloc-prof`)
- `daemon.rs`: Registers a `SIGUSR1` handler that calls `jemalloc_dump_profile()` via `tikv_jemalloc_ctl::raw::write("prof.dump")`
- The SIGUSR1 handler is always registered, but only dumps when built with `jemalloc-prof`
- Nix production builds use `libjemalloc_pic.a` (static linking) -- no runtime jemalloc dependency
- Nix dev shell uses `libjemalloc.so` (dynamic linking) for profiling support

## Reports

- [samples_vec memory leak](./reports/samples-vec-leak/README.md) - 768 MB heap growth from redundant sample copies during playback
