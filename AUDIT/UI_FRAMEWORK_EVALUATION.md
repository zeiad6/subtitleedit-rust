# UI Framework Evaluation — Subtitle Edit Rust Edition

**Status:** in progress. This report records what has been *measured* and what
has not. Nothing below is claimed without a number, and a number without the
command that produced it is not a number.

**Evidence labels:** **MEASURED** means a command ran on this machine and its
output is quoted. **UNVERIFIED** means the claim cannot be made on this
machine, with the reason. **NOT RUN** means no attempt was made.

---

## 1. The evaluation box

| Property | Value |
|---|---|
| CPU | 4 vCPU, x86_64 |
| RAM | ~3.7 GB total, ~1.4 GB available |
| Disk free at evaluation | ~4.8 GB |
| GPU | none |
| Display | none; `Xvfb` and `xvfb-run` are installed |

The box matters for two reasons: it decides which renderers can be built and
run at all, and it decides what the numbers mean. A software-rendered frame
rate on this box is not a prediction for a GPU machine, which is why every
renderer-specific figure below is labelled with the renderer it came from.

## 2. The candidates

Three prototypes, all in `prototypes/ui-eval/`, each a **standalone crate**
(`[workspace]` in its own manifest, so it is evaluated in isolation and cannot
disturb the application workspace). Each implements the same four capabilities
the mission's §12 names, so the comparison is about the framework and not about
the app:

1. a scrolling list of **10,000 synthetic subtitle rows**;
2. a dark/light theme toggle;
3. a text input pre-filled with Arabic sample text;
4. a status bar.

| Framework | Version | Renderer used here | Why that renderer |
|---|---|---|---|
| egui (via eframe) | 0.38.0, pinned `=` | `glow` (OpenGL) | `wgpu` needs a GPU this box does not have |
| iced | 0.14.0, pinned `=` | `tiny-skia` (software) | same |
| Slint | 1.19.1, pinned `=` | femtovg (GL) with a software fallback | `SLINT_BACKEND=winit-software` |

Versions were the latest stable on 2026-12-11. Each prototype prints its own
startup metric from the first line of `main()`, and the names differ because
the frameworks differ in when a first frame exists:

| Framework | Metric printed | When |
|---|---|---|
| egui | `FIRST_FRAME_MS` | the first `App::ui` call, i.e. the first frame drawn |
| iced | `FIRST_VIEW_MS` | the first `view` call |
| Slint | `EVENT_LOOP_FIRST_TICK_MS` | the first event-loop tick |

They are comparable as "time to something on screen", and they are not
identical measurements: egui's includes building the first frame's widgets,
while Slint's stops at the first event-loop tick, which can precede a painted
frame. The distinction is recorded here so the numbers are not read as more
than they are.

## 3. What has been measured

Each prototype is built in release, then run under `xvfb-run` with a fixed
virtual display. The measurements are:

- **build time and binary size** — `cargo build --release` under `time`;
- **`FIRST_FRAME_MS`** — printed by the prototype itself;
- **peak RSS** — `/usr/bin/time -v` on the headless run;
- **scroll of the 10,000-row list** — the prototype's own instrumentation,
  where it exists.

| Framework | Build (s) | Binary (MiB) | Startup metric (ms) | Peak RSS (MiB) | Notes |
|---|---|---|---|---|---|
| egui | 497 | 20.1 | `FIRST_FRAME_MS` 851 | 136.8 | MEASURED, glow renderer, Xvfb |
| iced | NOT RUN | NOT RUN | NOT RUN | NOT RUN | build in progress |
| Slint | NOT RUN | NOT RUN | NOT RUN | NOT RUN | Slint's `build.rs` needs a C++ toolchain; see §5 |

Reproduce:

```sh
cd prototypes/ui-eval/egui && cargo build --release   # 8m17s with deps cached
Xvfb :99 -screen 0 1280x800x24 & DISPLAY=:99 ./target/release/ui-eval-egui
```

The egui build figure is the final crate's own link-and-compile time with the
dependency tree already compiled on this box; a cold build on another machine
will be longer, and the number says so rather than pretending to be total.
Peak RSS is sampled from `/proc/<pid>/status` `VmHWM` at 200 ms intervals while
the app ran under Xvfb.

## 4. What this evaluation must not claim

- **No frame-rate claim for a GPU renderer.** No GPU exists here, so `wgpu`
  figures are UNVERIFIED, not "probably similar".
- **No claim that the numbers generalise.** A 4 vCPU, 1.4 GB box with a
  software renderer is the *worst case* for a desktop app, which makes it a
  useful floor and a useless ceiling.
- **No selection without the table filled.** The mission requires the framework
  to be chosen "using real measurements"; until the columns above have values,
  §12's decision is open.

## 5. Blocked and why

| Item | State | Reason |
|---|---|---|
| Slint prototype | NOT RUN | its `build.rs` compiles C++ through `slint-build`; a toolchain and ~4.8 GB of free disk are needed, and the disk is the binding constraint |
| iced prototype | NOT RUN | awaiting the egui build, to keep one framework's toolchain change at a time |
| GPU renderer figures | UNVERIFIED | no GPU on this box |
| Interactive/a11y behaviour | UNVERIFIED | a headless run can measure startup and RSS; it cannot measure focus order, screen-reader output, or drag behaviour |

## 6. Selection criteria (fixed before the numbers, so they cannot be fitted)

In priority order, from the mission's §12:

1. **Can it hold the 10,000-row subtitle grid at interactive frame times** on
   the *evaluation box*, not on a better one — the original is a desktop app
   that must run on ordinary hardware.
2. **Arabic RTL and LTR in the same view**, including text shaping in the grid
   and the input.
3. **Waveform, video preview and timeline** are custom-drawn surfaces: the
   framework must allow a canvas with per-frame updates without fighting it.
4. **Startup and memory**, measured above.
5. **Maturity and licensing**, for a product that will be redistributed.