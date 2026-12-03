# Examples

The three files in this directory are the synthetic fixtures used by the README Quickstart.

- `synthetic-runs.json` is a local workflow run export.
- `synthetic-git-log.txt` is a local Git history export.
- `synthetic-canaryfield-results.json` is an optional planted-defect catch table.

From the repo root, with `catchledger` on `PATH`:

```sh
mkdir -p /tmp/cl-demo
catchledger \
  --ci-history examples/synthetic-runs.json \
  --git-log examples/synthetic-git-log.txt \
  --canaryfield-results examples/synthetic-canaryfield-results.json \
  --output /tmp/cl-demo/ledger.json \
  --report /tmp/cl-demo/report.md \
  --packs-dir /tmp/cl-demo/packs
head -n 17 /tmp/cl-demo/report.md
```

The run prints nothing on success. The first 17 lines of the report are the totals (Fires 6, Blocks 3, Catches 1, False blocks 1, Unattributed blocks 1, Total cost USD 0.046000). The same command also writes `001-style-checks.json` and `002-unit-checks.json` under `--packs-dir`.

A second run in read-only check mode exits 0 in silence when the artifacts still match:

```sh
catchledger \
  --ci-history examples/synthetic-runs.json \
  --git-log examples/synthetic-git-log.txt \
  --canaryfield-results examples/synthetic-canaryfield-results.json \
  --check-report /tmp/cl-demo/report.md
```

The check prints nothing and exits `0`.
