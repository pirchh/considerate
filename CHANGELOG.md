# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project
uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.1.0] - Unreleased

Initial release.

### Added

- Response curves: `Constant`, `Linear`, `Polynomial`, `Logistic`, `Logit`,
  `Step`, `SmoothStep`, `Inverse` and `Piecewise`, with input and output
  clamped to `[0, 1]` and an ASCII plotter (`Curve::ascii_plot`).
- `Input` trait (implemented for closures), `InputRegistry` for name-based
  lookup, `Consideration`, and `Action` with weight, inertia and cooldown.
- Score combination via `Compensation::{None, Iaus, GeometricMean}`; IAUS
  make-up formula is the default.
- `Reasoner` with `Selection::HighestScore`, `WeightedRandomTopN` and
  `WeightedRandomBand` (seeded, per-agent RNG; `rand` feature), minimum
  score, fallback action and early-out pruning.
- Allocation-free `Reasoner::decide` once `ReasonerState` is sized.
- `DecisionTrace`: per-action and per-consideration record of every
  decision, printable as a table and serializable.
- `serde` feature: serialization for curves, settings and traces, plus the
  `data` module (`ReasonerDef`) for building reasoners from RON/JSON.
- `bevy` feature: `Brain<C>` component, `ConsideratePlugin<C>`,
  `ChosenAction` component and `ActionChanged` message (Bevy 0.20).
- Examples: `survival`, `data_driven` (with hot reload), `curve_gallery`,
  `bevy_headless`. Criterion benchmark `agents`.

[Unreleased]: https://github.com/pirchh/considerate/compare/v0.1.0...HEAD
[0.1.0]: https://github.com/pirchh/considerate/releases/tag/v0.1.0
