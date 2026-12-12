# UI Framework Decision — Subtitle Edit Rust Edition

**Status:** PROVISIONAL. The independent architecture review
(`AUDIT/ARCHITECTURE_REVIEW.md` §16) found that this document declared a
selection the evaluation's own gate said was open: the evaluation states the
decision stays open until scroll latency is measured or a GPU host is
authorized, and Slint was never measured at all. The decision below therefore
stands as the working choice for the shell now being built, and it is not a
claim that iced was proven superior. It is revisited when the evaluation's §8
conditions are met.

## 1. The candidates, corrected

The mission's brief lists "Avalonia" among the Rust options. **Avalonia is a
C#/.NET framework** — it is what the original Subtitle Edit uses, not a Rust
option. It is recorded here because a Rust product cannot adopt it without
reintroducing the .NET runtime the mission forbids. The Rust-native candidates
evaluated are egui, iced and Slint.

## 2. What was measured

| Framework | Binary | Startup | Peak RSS | Paint rate | Renderer |
|---|---|---|---|---|---|
| egui 0.38 | 20.1 MiB | 851 ms | 136.8 MiB | 78 fps | glow (OpenGL) |
| iced 0.14 | 10.7 MiB | 99 ms | 20.1 MiB | 425 fps | tiny-skia (software) |
| Slint 1.19 | — | — | — | — | not built: no C++ toolchain, 2.9 GB disk |

Every figure is a command's output, re-runnable per §10 of the evaluation.
Neither paint rate is a GPU prediction: both are software rendering into a
virtual framebuffer.

## 3. The decision: iced

**iced is the working choice for the production desktop application**, adopted
so the shell can be built now, and marked provisional until the evaluation's
missing measurements exist.

The reasons, in the order the selection criteria rank them:

1. **The 10,000-row grid, measured.** 425 fps against egui's 78 fps on the
   identical UI — the subtitle grid is the product's centre of gravity, and
   the framework that paints it ~5× faster on the *worst* hardware class is
   the right default. The measurement is a ceiling under synthetic load, but
   a ceiling that much higher is not an artefact of the driver.
2. **Startup and memory.** 99 ms against 851 ms, 20 MiB against 137 MiB. An
   editor that opens in a tenth of a second and idles in a twentieth of the
   memory is a better product for the same work. Part of the RSS gap is the
   renderer (software vs GL) and the evaluation says so.
3. **The architecture fits the product's shape.** A subtitle editor is a
   state machine over documents, not a retained-mode scene graph: iced's Elm
   architecture gives one `update`, one `view`, and typed messages, which is
   what the original's view-model layer already is.

## 4. What this decision does NOT claim

- **Scroll latency is unmeasured.** Synthetic wheel events never reached
  either app under Xvfb without a window manager, so the number a user feels
  is not in the table. iced's paint ceiling is evidence, not proof.
- **Slint is unmeasured.** No C++ toolchain was confirmed and disk ran out.
  Slint's declarative `.slint` files and its accessibility story are genuine
  advantages this evaluation never tested. If Slint is measured later and
  wins, this decision is revisited — the criteria are fixed and public.
- **egui's ecosystem is larger.** egui's immediate-mode widgets (plots, drag
  handles, tables) are more numerous than iced's, and the waveform and
  timeline are custom-drawn surfaces either way. iced's custom-widget path is
  less trodden; that is a risk this decision accepts, not one it denies.

## 5. What the decision commits to

- One production desktop app, in `apps/desktop`, built on iced 0.14. The
  `prototypes/ui-eval/egui` and `prototypes/ui-eval/slint` trees stay as
  evaluation artefacts; they are not carried forward as implementations.
- The egui measurements remain in the record: if the iced implementation
  fails on a custom surface, the fallback is already measured.
- iced's `tokio` feature is already enabled in the prototype (for the
  measurement subscription); the production app uses it for the async task
  bridge (transcription, download, translation progress).