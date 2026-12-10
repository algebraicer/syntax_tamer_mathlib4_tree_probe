//! Merges the per-shard evidence JSON files into one file per package.
//!
//! usage: merge_evidence <parts-dir> <out-dir> <matrix-json>
//!   parts-dir:   contains one `evidence-<package>-<idx>/<package>.<idx>.json` per matrix entry
//!   matrix-json: the `{"include": [{"package", "idx", "cnt"}, ...]}` used to run the shards
//! exit codes: 0 = merged, 1 = some shard FAILed (nothing is written), 2 = missing/inconsistent evidence or bad input

use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

fn die(msg: String) -> ! {
    eprintln!("error: {}", msg);
    std::process::exit(2);
}

fn load(path: &Path) -> Value {
    let s = std::fs::read_to_string(path).unwrap_or_else(|e| die(format!("{}: {}", path.display(), e)));
    serde_json::from_str(&s).unwrap_or_else(|e| die(format!("{}: {}", path.display(), e)))
}

fn num(v: &Value, key: &str, ctx: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or_else(|| die(format!("{}: missing or invalid `{}`", ctx, key)))
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 4 {
        die("usage: merge_evidence <parts-dir> <out-dir> <matrix-json>".into());
    }
    let (parts, out) = (Path::new(&args[1]), Path::new(&args[2]));
    let matrix: Value = serde_json::from_str(&args[3]).unwrap_or_else(|e| die(format!("matrix: {}", e)));
    let include = matrix
        .get("include")
        .and_then(Value::as_array)
        .unwrap_or_else(|| die("matrix: missing `include`".into()));

    let mut expected: BTreeMap<String, (u64, Vec<u64>)> = BTreeMap::new();
    for e in include {
        let pkg = e.get("package").and_then(Value::as_str).unwrap_or_else(|| die("matrix: missing `package`".into()));
        let (idx, cnt) = (num(e, "idx", pkg), num(e, "cnt", pkg));
        let ent = expected.entry(pkg.to_string()).or_insert((cnt, Vec::new()));
        if ent.0 != cnt {
            die(format!("matrix: inconsistent cnt for {}", pkg));
        }
        ent.1.push(idx);
    }

    let mut merged: Vec<(String, Value)> = Vec::new();
    let mut failed: Vec<String> = Vec::new();
    for (pkg, (cnt, idxs)) in &expected {
        let mut idxs = idxs.clone();
        idxs.sort();
        if idxs != (0..*cnt).collect::<Vec<u64>>() {
            die(format!("matrix: shards of {} are not exactly 0..{}", pkg, cnt));
        }
        let failed_before = failed.len();
        let mut common: Option<Vec<Value>> = None;
        let mut counts = [0u64; 4];
        let mut total_ns = 0u64;
        let mut files: Vec<Value> = Vec::new();
        for idx in idxs {
            let ctx = format!("{}.{}", pkg, idx);
            let path = parts.join(format!("evidence-{}-{}", pkg, idx)).join(format!("{}.json", ctx));
            let v = load(&path);
            if v.get("package").and_then(Value::as_str) != Some(pkg.as_str())
                || num(&v, "shard", &ctx) != idx
                || num(&v, "shards", &ctx) != *cnt
            {
                die(format!("{}: package/shard/shards do not match the matrix", ctx));
            }
            let mut cur = Vec::new();
            for k in ["jobs", "tree_dump", "archive"] {
                cur.push(v.get(k).cloned().unwrap_or_else(|| die(format!("{}: missing `{}`", ctx, k))));
            }
            match &common {
                None => common = Some(cur),
                Some(c) => {
                    if *c != cur {
                        die(format!("{}: jobs/tree_dump/archive differ from the other shards of {}", ctx, pkg));
                    }
                }
            }
            let c = v.get("counts").unwrap_or_else(|| die(format!("{}: missing `counts`", ctx)));
            for (i, k) in ["total", "match", "mismatch", "missing"].iter().enumerate() {
                counts[i] += num(c, k, &ctx);
            }
            total_ns = total_ns
                .checked_add(num(&v, "total_parse_ns", &ctx))
                .unwrap_or_else(|| die(format!("{}: total_parse_ns overflow", ctx)));
            match v.get("result").and_then(Value::as_str) {
                Some("PASS") => {}
                Some("FAIL") => failed.push(ctx.clone()),
                _ => die(format!("{}: invalid `result`", ctx)),
            }
            let fs = v.get("files").and_then(Value::as_array).unwrap_or_else(|| die(format!("{}: missing `files`", ctx)));
            files.extend(fs.iter().cloned());
        }
        if counts[0] != files.len() as u64 {
            die(format!("{}: counts.total ({}) != number of files ({})", pkg, counts[0], files.len()));
        }
        files.sort_by(|a, b| a["file"].as_str().cmp(&b["file"].as_str()));
        if files.windows(2).any(|w| w[0]["file"] == w[1]["file"]) {
            die(format!("{}: duplicate file entries across shards", pkg));
        }
        let common = common.unwrap();
        let result = if failed.len() == failed_before { "PASS" } else { "FAIL" };
        merged.push((
            pkg.clone(),
            json!({
                "package": pkg,
                "jobs": common[0],
                "result": result,
                "counts": {"total": counts[0], "match": counts[1], "mismatch": counts[2], "missing": counts[3]},
                "tree_dump": common[1],
                "archive": common[2],
                "total_parse_ns": total_ns,
                "files": files,
            }),
        ));
    }

    if !failed.is_empty() {
        eprintln!("FAIL: failed shards: {}", failed.join(", "));
        std::process::exit(1);
    }
    std::fs::create_dir_all(out).unwrap_or_else(|e| die(format!("{}: {}", out.display(), e)));
    for (pkg, j) in &merged {
        let p = out.join(format!("{}.json", pkg));
        std::fs::write(&p, serde_json::to_string_pretty(j).unwrap() + "\n").unwrap_or_else(|e| die(format!("{}: {}", p.display(), e)));
        println!("merged {}", p.display());
    }
}
