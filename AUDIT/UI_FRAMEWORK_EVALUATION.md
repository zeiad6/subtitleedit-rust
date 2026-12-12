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
| iced | <1 (re-link) | 10.7 | `FIRST_VIEW_MS` 99 | 20.1 | MEASURED, tiny-skia software renderer, Xvfb |
| Slint | NOT RUN | NOT RUN | NOT RUN | NOT RUN | no C++ toolchain confirmed; disk fell to 2.9 GB |

Reproduce:

```sh
cd prototypes/ui-eval/egui && cargo build --release   # 8m17s cold for this crate
Xvfb :99 -screen 0 1280x800x24 & DISPLAY=:99 ./target/release/ui-eval-egui
```

Peak RSS is sampled from `/proc/<pid>/status` `VmHWM` at 200 ms intervals while
the app ran under Xvfb. The iced build figure is a re-link after fixing four
API breaks in the prototype (below), so it is not a build-cost measurement.

**The comparison, stated once and carefully.** iced's first view lands in 99 ms
against egui's 851 ms to first frame, and its peak RSS is 20 MiB against 137
MiB. The two metrics are not identical (§2), and egui's includes building the
first frame's widgets while iced's stops at the first `view` call — but the RSS
gap is large enough that it is not explained by the metric difference alone.
What it *is* explained by, and must be stated: egui here runs the `glow`
(OpenGL) renderer, which pulls in a GL context and driver-side allocations,
while iced runs the `tiny-skia` software renderer. **This is a renderer
comparison as much as a framework comparison**, and the report does not claim
otherwise.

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
| Slint prototype | NOT RUN | its `build.rs` compiles C++ through `slint-build`; a C++ toolchain has not been confirmed on this box, and free disk fell from 4.8 GB to 3.5 GB during the egui and iced builds, so disk is now the binding constraint |
| iced prototype | build in progress | dependency tree compiled at 17:13; the release build is running now |
| GPU renderer figures | UNVERIFIED | no GPU on this box |
| Interactive/a11y behaviour | UNVERIFIED | a headless run can measure startup and RSS; it cannot measure focus order, screen-reader output, or drag behaviour |
| Frame rate under scroll | UNVERIFIED | a headless run paints into a virtual framebuffer with no vsync signal to measure against; see §5 |

## 6. What the headless numbers do and do not mean

A startup figure and a peak RSS are real measurements of this binary on this
machine, and they are worth comparing between frameworks because all three run
the same four capabilities. What they are not:

- **not a frame-rate measurement.** Software rendering into an Xvfb
  framebuffer has no vsync and no user input; a frame time measured there
  does not predict the editing experience.
- **not a GPU prediction.** None of these renderers used a GPU.
- **not a full build cost.** The egui figure is the final crate's own build
  with the dependency tree already compiled here.

## 7. Selection criteria (fixed before the numbers, so they cannot be fitted)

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

---

## 8. What a selection would still need

The criteria in §7 of this report are fixed, and two of them cannot be
measured on this box at all: interactive frame times under scroll (§5) and
the custom-drawn surfaces the timeline and waveform need. A selection made
now would rest on startup, RSS and binary size alone, which is a real but
partial basis — so the decision is recorded as open until either the scroll
instrumentation exists or a GPU host is authorized, whichever the owner
prefers.

---

## 9. What the delivered prototypes actually were

Neither prototype had ever been compiled to a binary before this evaluation.
The `target/` directories showed dependency trees built at 17:13 (egui 253 MB,
iced 142 MB) and no `ui-eval-*` executable, which means the earlier workstream
compiled the dependencies and stopped. No measurement, no report and no
selection existed; the READMEs described work that had not finished.

The iced prototype also **did not compile against its own pinned version**
(iced 0.14.0): four API breaks — `Space::new()` takes no arguments, a `style`
closure takes the theme *and* the widget status, and a `map` over widgets must
produce `Element`s. All four were fixed here, and the fixes are in the
prototype's `src/main.rs`. The measurement above is of iced 0.14 as it actually
is, not as the prototype's author assumed it was.

That is the second time in this repository's history that a workstream reported
work that had not been run. Both times the evidence was the absence of an
artifact where a report claimed one.
