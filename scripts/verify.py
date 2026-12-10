#!/usr/bin/env python3
"""Compares the output of the tree_dump binary with the ground truth, file by file.

usage: verify.py <package> <package-root> <truth-dir> <tree_dump-binary> [jobs [shard shards]]
  tree_dump is launched once per batch of BATCH files; with 2+ files it prefixes each file's output with `FILE <path>`.
  truth-dir holds <package>/<relative path>.txt (CMD lines of Lean's syntax trees).
  env: LEAN_UPSTREAM, LEAN_MATHLIB (passed through to tree_dump)
Success (exit 0) only if every ground-truth file is matched: mismatch 0, missing 0.
"""
import os, subprocess, sys

BATCH = 200
from concurrent.futures import ThreadPoolExecutor

def main():
    if len(sys.argv) < 5:
        sys.exit(__doc__)
    pkg, root, truth, binary = sys.argv[1:5]
    jobs = int(sys.argv[5]) if len(sys.argv) > 5 else 1
    shard = int(sys.argv[6]) if len(sys.argv) > 6 else 0
    shards = int(sys.argv[7]) if len(sys.argv) > 7 else 1
    if shards < 1 or not 0 <= shard < shards:
        sys.exit('invalid shard/shards')
    base = os.path.join(truth, pkg)
    rels = []
    for d, _, fs in os.walk(base):
        for f in fs:
            if f.endswith('.lean.txt'):
                rels.append(os.path.relpath(os.path.join(d, f), base)[:-4])
    rels.sort()
    rels = rels[shard::shards]

    def judge(rel, got):
        want = open(os.path.join(base, rel + '.txt'), encoding='utf-8').read()
        if got == want:
            return rel, 'match', ''
        x, y = want.splitlines(), got.splitlines()
        first = next((i for i in range(max(len(x), len(y))) if (x[i] if i < len(x) else None) != (y[i] if i < len(y) else None)), 0)
        return rel, 'mismatch', f'first differing command #{first}'

    def check_batch(batch):
        paths = [os.path.join(root, rel) for rel in batch]
        try:
            r = subprocess.run([binary] + paths, capture_output=True, text=True, encoding='utf-8')
        except Exception as e:
            return [(rel, 'missing', str(e)) for rel in batch]
        err = (r.stderr or '').strip()[:200]
        outs = {}
        if len(batch) == 1:
            if r.returncode == 0:
                outs[paths[0]] = r.stdout
        else:
            cur, buf = None, []
            for line in r.stdout.splitlines(keepends=True):
                if line.startswith('TIME ') and cur is not None and not buf:
                    continue
                if line.startswith('FILE '):
                    if cur is not None:
                        outs[cur] = ''.join(buf)
                    cur, buf = line[5:].rstrip('\n'), []
                else:
                    buf.append(line)
            if cur is not None:
                outs[cur] = ''.join(buf)
        return [judge(rel, outs[p]) if p in outs else (rel, 'missing', err) for rel, p in zip(batch, paths)]

    batches = [rels[i:i + BATCH] for i in range(0, len(rels), BATCH)]
    counts = {'match': 0, 'mismatch': 0, 'missing': 0}
    bad = []
    with ThreadPoolExecutor(max_workers=jobs) as ex:
        for res in ex.map(check_batch, batches):
            for rel, st, info in res:
                counts[st] += 1
                print(f'{st.upper():8} {rel}', flush=True)
                if st != 'match':
                    bad.append(f'{st}\t{rel}\t{info}')
    total = len(rels)
    out = f'{pkg}.mismatch.txt' if shards == 1 else f'{pkg}.{shard}.mismatch.txt'
    with open(out, 'w', encoding='utf-8') as f:
        f.write('\n'.join(bad) + ('\n' if bad else ''))
    print(f'{pkg}: matched {counts["match"]}/{total}, mismatch {counts["mismatch"]}, missing {counts["missing"]}')
    ok = total > 0 and counts['match'] == total
    print('RESULT:', 'PASS' if ok else 'FAIL')
    sys.exit(0 if ok else 1)

main()
