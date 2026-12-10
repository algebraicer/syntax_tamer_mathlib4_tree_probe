# syntax_tamer_mathlib4_tree_probe

Public verification harness and published evidence for a Rust port of the Lean 4 syntax parser
(`syntax_tamer_mathlib4`, closed source).

This repository does not contain the port. It contains the workflow and the program that compare
the port's output with Lean's own, and each run publishes its results as a GitHub Release.

## What is verified

For each `.lean` file of Mathlib and of its dependency packages (aesop, batteries, Cli, importGraph,
LeanSearchClient, plausible, proofwidgets, Qq), the port's `tree_dump` binary parses the file and
prints the syntax tree of every command as an S-expression:

    CMD <n> <s-expression>

The expected output (the ground truth) comes from Lean itself and is published as release assets
(`<package>.tar.zst` and `.sha256`) in
[`algebraicer/mathlib4_syntax_tree`](https://github.com/algebraicer/mathlib4_syntax_tree).
A file matches only if the port's output is string-identical to the ground truth.
A run passes only if at least one file was checked and every file matches (mismatch 0, missing 0).

Versions are selected by `lean-toolchain` (currently `leanprover/lean4:v4.33.1`). The workflow resolves
the matching Mathlib commit from the tag and checks that Mathlib's own `lean-toolchain` agrees.

## Contents

| Path | Role |
|---|---|
| `.github/workflows/verify.yml` | The verification workflow (manual dispatch). |
| `verifier/` | Rust program: runs `tree_dump`, compares with the ground truth, writes evidence JSON. |
| `lean-toolchain` | Lean version to verify; Mathlib is resolved from it. |

## How a run works

1. `plan` resolves the Mathlib commit and builds the job matrix: one job per dependency package and
   `shards` jobs for Mathlib (default 16).
2. Each `verify` job downloads
   - the `tree_dump` Linux x86_64 binary and `mathlib-archive.bin` from a private release of
     `algebraicer/syntax_tamer_mathlib4_bin` (SHA-256 checked),
   - the ground truth for its package (SHA-256 checked),
   - the sources of Lean, Mathlib and the dependency packages via `git` (revisions from Mathlib's
     `lake-manifest.json`). No Lean toolchain is installed and nothing is built with `lake`.
3. `verifier` runs `tree_dump` once per batch of 200 files (not once per file), splits the output per
   file and compares it with the ground truth.
4. `pack` collects the evidence of all shards and publishes a release named
   `mathlib-<lean version>-<first 10 chars of the Mathlib commit>-syntax-tree-verify`
   (an optional suffix allows re-publishing the same version).

## Evidence

Each release contains `evidence.tar.zst` (plus `.sha256`) holding one JSON file per package (shards merged,
`files[]` sorted by path) with:

- `result` (PASS/FAIL) and `counts` (total, match, mismatch, missing)
- `jobs`: number of parallel `tree_dump` jobs per shard
- `tree_dump` and `archive`: size in bytes and SHA-256 of the binary and of `mathlib-archive.bin`
- `files[]`: per-file `status` and `parse_ns`
- `total_parse_ns`: sum of `parse_ns` over all files of the package

`parse_ns` is the time `tree_dump` reports for one file, in nanoseconds: from reading the source to having
the syntax trees of all its commands. Writing the output is not included.

## Comparing with Lean

Both sides record the time needed to obtain the syntax trees of a file, so `total_parse_ns` is directly
comparable per package. For Lean, `parse_ns` is one `lean --run` invocation per file, which includes
starting Lean and importing the built Mathlib (`.olean` files), both of which Lean needs in order to parse.

The evidence of each side is published as `evidence.tar.zst` in the releases of:

| Side | Releases | Tag |
|---|---|---|
| Port (this repository) | this repository | `mathlib-<version>-<commit>-syntax-tree-verify` |
| Lean (ground truth) | [`algebraicer/mathlib4_syntax_tree`](https://github.com/algebraicer/mathlib4_syntax_tree) | `mathlib-<version>-<commit>-syntax-tree-truth` |

Measured values for `mathlib-v4.33.1-0df444a360` (ratio = Lean / port):

| package | lean_s | port_s | time | lean_env_GB | port_env_MB | env |
|---|---:|---:|---:|---:|---:|---:|
| Cli | 12.00 | 10.84 | 1x | 8.109 | 67.7 | 120x |
| LeanSearchClient | 826.21 | 5.02 | 165x | 8.109 | 68.5 | 118x |
| Mathlib | 32902.15 | 2393.24 | 14x | 8.109 | 95.6 | 85x |
| Qq | 44.20 | 5.79 | 8x | 8.109 | 95.6 | 85x |
| aesop | 431.01 | 93.78 | 5x | 8.109 | 69.1 | 117x |
| batteries | 445.37 | 76.87 | 6x | 8.109 | 68.3 | 119x |
| importGraph | 64.70 | 64.75 | 1x | 8.109 | 67.6 | 120x |
| plausible | 56.40 | 7.49 | 8x | 8.109 | 68.4 | 119x |
| proofwidgets | 80.79 | 72.41 | 1x | 8.109 | 68.5 | 118x |
| **TOTAL** | **34862.83** | **2730.20** | **13x** | | | |

- `lean_s` / `port_s`: `total_parse_ns` in seconds.
- `lean_env_GB`: `mathlib_dir.bytes` of the Lean evidence, i.e. the built Mathlib directory including all
  `.olean` files (the disk space needed to set up the environment for parsing). It is the same for all packages.
- `port_env_MB`: `tree_dump.bytes + archive.bytes` of the port evidence (measured after the run).

## Limits

- The port is closed source; the binary can only be downloaded from the private release.
- Only the syntax trees (`CMD` lines) are compared, not messages or elaboration results.
- Results apply to the Lean and Mathlib versions of the release they belong to.
