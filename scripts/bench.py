#!/usr/bin/env python3
"""Reproducible synthetic benchmark harness for catchledger."""
import argparse, json, pathlib, shutil, statistics, subprocess, tempfile, time

def median_ms(fn, repeats=5):
    fn()
    samples = []
    for _ in range(repeats):
        t0 = time.perf_counter()
        fn()
        samples.append((time.perf_counter() - t0) * 1000.0)
    return statistics.median(samples)

def main():
    ap = argparse.ArgumentParser(description="Run synthetic catchledger benchmarks")
    ap.add_argument("--bin", default="target/release/catchledger", help="Path to catchledger binary")
    args = ap.parse_args()
    bin_path = str(pathlib.Path(args.bin).resolve())

    print("| Workload | write mode (ms) | --check-ledger (ms) |")
    print("| --- | ---: | ---: |")
    with tempfile.TemporaryDirectory() as tmp:
        tdir = pathlib.Path(tmp)
        for n_runs in [100, 400, 1000]:
            n_commits = n_runs // 2
            runs_p = tdir / f"runs-{n_runs}.json"
            git_p = tdir / f"git-{n_runs}.txt"
            out = tdir / f"out-{n_runs}"
            shas = [f"{i + 1:040x}" for i in range(n_commits)]
            glines = []
            for i, sha in enumerate(shas):
                parent = shas[i - 1] if i > 0 else ""
                day = 1 + (i % 28)
                glines.extend([
                    f"commit {sha}",
                    f"parents {parent}" if parent else "parents ",
                    f"date 2026-01-{day:02d}T12:{(i % 60):02d}:00Z",
                    f"subject synthetic commit {i}",
                    f"M\tsrc/mod_{i % 20:02d}.rs",
                    "",
                ])
            git_p.write_text("\n".join(glines), encoding="utf-8")
            w_runs = []
            for r_idx in range(n_runs):
                c_idx = min(r_idx // 2, n_commits - 1)
                day = 1 + (c_idx % 28)
                w_runs.append({
                    "id": 100000 + r_idx,
                    "name": f"check-{r_idx % 10:02d}",
                    "head_sha": shas[c_idx],
                    "status": "completed",
                    "conclusion": "failure" if (r_idx % 5 == 0 and c_idx + 1 < n_commits) else "success",
                    "run_attempt": 1,
                    "created_at": f"2026-01-{day:02d}T11:59:55Z",
                    "run_started_at": f"2026-01-{day:02d}T12:00:00Z",
                    "updated_at": f"2026-01-{day:02d}T12:01:30Z",
                })
            runs_p.write_text(json.dumps({"repo": "synthetic-bench", "workflow_runs": w_runs}), encoding="utf-8")

            def do_score():
                shutil.rmtree(out, ignore_errors=True)
                out.mkdir(parents=True, exist_ok=True)
                subprocess.run([bin_path, "--ci-history", str(runs_p), "--git-log", str(git_p), "--output", str(out / "ledger.json"), "--report", str(out / "report.md"), "--packs-dir", str(out / "packs")], check=True, capture_output=True)

            s_ms = median_ms(do_score)
            c_ms = median_ms(lambda: subprocess.run([bin_path, "--ci-history", str(runs_p), "--git-log", str(git_p), "--check-ledger", str(out / "ledger.json")], check=True, capture_output=True))
            print(f"| {n_runs} runs / {n_commits} commits | {s_ms:.2f} | {c_ms:.2f} |")

if __name__ == "__main__":
    main()
