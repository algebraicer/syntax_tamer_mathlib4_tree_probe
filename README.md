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

Both sides record the time needed to obtain the syntax trees, so compare `total_parse_ns` per package.
The values are not repeated here; read them from the evidence of each release:

| Side | Releases | Asset |
|---|---|---|
| Port (this repository) | Releases of this repository, tag `mathlib-<version>-<commit>-syntax-tree-verify` | `evidence.tar.zst` |
| Lean (ground truth) | Releases of [`algebraicer/mathlib4_syntax_tree`](https://github.com/algebraicer/mathlib4_syntax_tree), tag `mathlib-<version>-<commit>-syntax-tree-truth` | `evidence.tar.zst` |

The Lean evidence additionally records `mathlib_dir.bytes`: the size of the built Mathlib directory including
all `.olean` files, i.e. the disk space needed to set up the environment for parsing.

## Limits

- The port is closed source; the binary can only be downloaded from the private release.
- Only the syntax trees (`CMD` lines) are compared, not messages or elaboration results.
- Results apply to the Lean and Mathlib versions of the release they belong to.
