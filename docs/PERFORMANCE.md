# Catchledger Performance and Footprint

Catchledger parses CI workflow-run exports, reconstructs Git commit ancestry, attributes catches versus bare-retry false blocks, prices compute minutes and optional LLM token spend in exact fixed-point `DecimalValue` arithmetic, and emits `catchledger-ledger/1` plus per-check `catchledger-pack/1` files in memory with zero external crates.

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/david-engelmann/catchledger/main/docs/media/benchmark-chart-dark.svg">
    <img src="https://raw.githubusercontent.com/david-engelmann/catchledger/main/docs/media/benchmark-chart-light.svg" alt="catchledger synthetic benchmark latency chart" width="900">
  </picture>
</p>

## Measured Synthetic Benchmarks

Measured over five timed iterations (after warm-up) across `10` distinct CI checks on `arm64-darwin` with `rustc 1.99.1 (58cf8f9c3 2026-10-13) (Homebrew)` against the `--release` `catchledger` binary using `--git-log`.

| Synthetic workload (`10` checks) | Write mode (`ledger` + `report` + `packs`) median | Read-only `--check-ledger` median |
| --- | ---: | ---: |
| `100` workflow runs / `50` commits | `64.89 ms` | `36.43 ms` |
| `400` workflow runs / `200` commits | `130.37 ms` | `135.93 ms` |
| `1,000` workflow runs / `500` commits | `1081.76 ms` | `993.62 ms` |

## Scaling Characteristics and Resource Bounds

- **Post-block Git DAG walk (`src/ledger.rs`)** For each failed block run, Catchledger searches descendant commits up to validating green runs to check whether flagged paths were modified, making `--git-log` files scoped to the active CI window (`--since` or recent branch history) significantly faster than multi-year repository histories.
- **Subprocess timeout on `--git-repo` (`src/ingest.rs`)** When reading directly from a local Git clone via `--git-repo`, Catchledger bounds `git log` execution with a strict `120` second timeout so hung filesystems never stall CI pipelines.
- **Exact decimal accounting (`src/decimal.rs`)** Intermediate decimal arithmetic uses 28-significant-digit round-half-even rules while six-place USD costs, flake rates, and false-block rates use round-half-up quantization with zero IEEE-754 rounding drift.
- **Binary footprint** `918.9 KiB` `--release` binary (`aarch64-apple-darwin`) with `0` external Rust dependencies.

## Reproducing Locally

Run the self-contained synthetic benchmark harness from a repository checkout.

```sh
cargo build --release --locked
python3 scripts/bench.py --bin target/release/catchledger
```
