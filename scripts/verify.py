#!/usr/bin/env python3
"""Compares the output of the tree_dump binary with the ground truth, file by file.

usage: verify.py <package> <package-root> <truth-dir> <tree_dump-binary> [jobs [shard shards]]
  truth-dir holds <package>/<relative path>.txt (CMD lines of Lean's syntax trees).
  env: LEAN_UPSTREAM, LEAN_MATHLIB (passed through to tree_dump)
Success (exit 0) only if every ground-truth file is matched: mismatch 0, missing 0.
"""
import os, subprocess, sys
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

    def check(rel):
        want = open(os.path.join(base, rel + '.txt'), encoding='utf-8').read()
        try:
            r = subprocess.run([binary, os.path.join(root, rel)], capture_output=True, text=True, encoding='utf-8')
        except Exception as e:
            return rel, 'missing', str(e)
        if r.returncode != 0:
            return rel, 'missing', (r.stderr or '').strip()[:200]
        got = r.stdout
        if got == want:
            return rel, 'match', ''
        a, b = want.splitlines(), got.splitlines()
        first = next((i for i in range(max(len(a), len(b))) if (a[i] if i < len(a) else None) != (b[i] if i < len(b) else None)), 0)
        return rel, 'mismatch', f'first differing command #{first}'

    counts = {'match': 0, 'mismatch': 0, 'missing': 0}
    bad = []
    with ThreadPoolExecutor(max_workers=jobs) as ex:
        for rel, st, info in ex.map(check, rels):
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
