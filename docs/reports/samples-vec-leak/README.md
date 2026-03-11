# Report: `samples_vec()` Memory Leak

**Date:** 2026-03-09
**Status:** Identified, fix pending

## Problem

Playing long audio files (~8 min) repeatedly caused daemon RAM to grow to ~700-800 MB and never reclaim.

## Profiling Method

jemalloc heap profiling with `_RJEM_MALLOC_CONF="prof:true,prof_active:true,lg_prof_sample:17"`. See [PROFILING.md](PROFILING.md) for setup details.

## Baseline (daemon idle)

**Total: 21.9 MB**

- 99.4% from `std::backtrace_rs` DWARF parsing (debug build artifact, not a concern)
- 0.6% runtime initialization

![Baseline flamegraph](heap-flamegraph-baseline.svg)

## After Playing Songs Repeatedly

**Total: 789.9 MB**

| Allocator | MB | % |
|---|---|---|
| `CachedAudio::samples_vec()` -> `::alloc` | 768.4 | 97.3% |
| `std::backtrace_rs` (debug) | 21.5 | 2.7% |

![After plays flamegraph](heap-flamegraph-after-plays.svg)

## Growth (diff)

**Delta: +768 MB**

The entire growth comes from a single call chain:

```
plentysound::daemon::run_daemon::{{closure}}
  plentysound::app::DaemonApp::apply_command
    plentysound::app::DaemonApp::play_selected_song
      plentysound::audio_cache::CachedAudio::samples_vec    <-- 768 MB
        alloc::slice::::to_vec
          alloc::raw_vec::RawVecInner::try_allocate_in
            ::alloc
```

## Root Cause

`play_selected_song()` at `app.rs:351` calls `cached_audio.samples_vec()` which does `as_samples().to_vec()` -- copying the entire mmap'd sample buffer into a new heap-allocated `Vec<f32>` on every play.

For an 8-minute stereo 44.1kHz file: `8 * 60 * 44100 * 2 * 4 bytes = ~169 MB` per play.

The copy is wrapped in `Arc<Vec<f32>>` and sent to a spawned PipeWire playback thread. Each concurrent or sequential play creates a new 169 MB allocation. With `MAX_CONCURRENT_PLAYBACKS = 4` and sequential plays, allocations accumulate.

The mmap'd file (the actual cache) is zero-cost, but `samples_vec()` defeats the purpose by copying the data off the mmap into the heap every time.

## Fix

Eliminate `samples_vec()`. Make `CachedAudio` `Arc`-shareable and have PipeWire playback threads read directly from `as_samples()` (the mmap slice). This is zero-copy -- no heap allocation regardless of how many times the song is played.


![After fix flamegraph](heap-flamegraph-after-fix.svg)
