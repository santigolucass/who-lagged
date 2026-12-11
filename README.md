# Who Lagged?

A very lightweight Windows tool that records what your PC's hardware is doing while you play,
finds stutters, FPS drops and crashes, and tells you in plain words what most likely caused them.

Status: early development. NVIDIA GPUs only for v1. English and Portuguese (pt-BR).

## Develop

```bash
cargo test                       # all cross-platform crates (macOS, Linux, Windows)
cargo xwin build --release --target x86_64-pc-windows-msvc   # Windows build from macOS
```

Design: `docs/superpowers/specs/`. Plans: `docs/superpowers/plans/`.

Licence: MIT. Frame capture uses Intel's open-source PresentMon.
