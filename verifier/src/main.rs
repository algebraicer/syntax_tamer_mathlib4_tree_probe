//! Compares the output of the tree_dump binary with the ground truth and records evidence.
//!
//! verifier <package> <package-root> <truth-dir> <tree_dump-binary> [jobs [shard shards]]
//!          [--archive FILE] [--evidence OUT.json]
//!   truth-dir holds <package>/<relative path>.txt (CMD lines of Lean's syntax trees).
//!   tree_dump is launched once per batch of BATCH files; its output is split on `FILE <path>`
//!   lines, each followed by a `TIME <ns>` line (parse time of that file).
//! Exit 0 only if every ground-truth file matches exactly: mismatch 0, missing 0.
use serde_json::json;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::Instant;

const BATCH: usize = 200;

struct Res {
    rel: String,
    status: &'static str,
    info: String,
    parse_ns: Option<u128>,
}

fn walk(dir: &Path, base: &Path, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, base, out);
        } else if p.to_string_lossy().ends_with(".lean.txt") {
            let rel = p.strip_prefix(base).unwrap().to_string_lossy().to_string();
            out.push(rel[..rel.len() - 4].to_string());
        }
    }
}

fn sha256_file(p: &Path) -> Option<(u64, String)> {
    let b = std::fs::read(p).ok()?;
    let mut h = Sha256::new();
    h.update(&b);
    Some((b.len() as u64, h.finalize().iter().map(|x| format!("{:02x}", x)).collect()))
}

fn judge(rel: &str, want: &str, got: &str, ns: Option<u128>) -> Res {
    if want == got {
        return Res { rel: rel.into(), status: "match", info: String::new(), parse_ns: ns };
    }
    let (a, b): (Vec<&str>, Vec<&str>) = (want.lines().collect(), got.lines().collect());
    let first = (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i)).unwrap_or(0);
    Res { rel: rel.into(), status: "mismatch", info: format!("first differing command #{}", first), parse_ns: ns }
}

fn check_batch(batch: &[String], root: &str, base: &Path, binary: &str) -> Vec<Res> {
    let paths: Vec<String> = batch.iter().map(|r| Path::new(root).join(r).to_string_lossy().to_string()).collect();
    let out = match Command::new(binary).args(&paths).output() {
        Ok(o) => o,
        Err(e) => return batch.iter().map(|r| Res { rel: r.clone(), status: "missing", info: e.to_string(), parse_ns: None }).collect(),
    };
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let err: String = String::from_utf8_lossy(&out.stderr).trim().chars().take(200).collect();
    // path -> (output, parse ns)
    let mut outs: std::collections::HashMap<String, (String, Option<u128>)> = std::collections::HashMap::new();
    if batch.len() == 1 {
        if out.status.success() {
            outs.insert(paths[0].clone(), (stdout, None));
        }
    } else {
        let mut cur: Option<(String, Option<u128>, String)> = None;
        for line in stdout.split_inclusive('\n') {
            if let Some(p) = line.strip_prefix("FILE ") {
                if let Some((c, ns, buf)) = cur.take() {
                    outs.insert(c, (buf, ns));
                }
                cur = Some((p.trim_end_matches('\n').to_string(), None, String::new()));
            } else if let Some((_, ns, buf)) = cur.as_mut() {
                if buf.is_empty() && ns.is_none() && line.starts_with("TIME ") {
                    *ns = line[5..].trim().parse().ok();
                } else {
                    buf.push_str(line);
                }
            }
        }
        if let Some((c, ns, buf)) = cur.take() {
            outs.insert(c, (buf, ns));
        }
    }
    batch
        .iter()
        .zip(paths.iter())
        .map(|(rel, p)| match outs.get(p) {
            Some((got, ns)) => {
                let want = std::fs::read_to_string(base.join(format!("{}.txt", rel))).unwrap_or_default();
                judge(rel, &want, got, *ns)
            }
            None => Res { rel: rel.clone(), status: "missing", info: err.clone(), parse_ns: None },
        })
        .collect()
}

fn main() {
    let mut pos: Vec<String> = Vec::new();
    let (mut archive, mut evidence): (Option<String>, Option<String>) = (None, None);
    let mut it = std::env::args().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--archive" => archive = it.next(),
            "--evidence" => evidence = it.next(),
            _ => pos.push(a),
        }
    }
    if pos.len() < 4 {
        eprintln!("usage: verifier <package> <package-root> <truth-dir> <tree_dump-binary> [jobs [shard shards]] [--archive FILE] [--evidence OUT.json]");
        std::process::exit(2);
    }
    let (pkg, root, truth, binary) = (pos[0].clone(), pos[1].clone(), pos[2].clone(), pos[3].clone());
    let num = |i: usize, d: usize| pos.get(i).map(|s| s.parse::<usize>().expect("number")).unwrap_or(d);
    let (jobs, shard, shards) = (num(4, 1), num(5, 0), num(6, 1));
    if shards < 1 || shard >= shards {
        eprintln!("invalid shard/shards");
        std::process::exit(2);
    }
    let base: PathBuf = Path::new(&truth).join(&pkg);
    let mut rels = Vec::new();
    walk(&base, &base, &mut rels);
    rels.sort();
    let rels: Vec<String> = rels.into_iter().skip(shard).step_by(shards).collect();
    let batches: Vec<&[String]> = rels.chunks(BATCH).collect();

    let t0 = Instant::now();
    let next = AtomicUsize::new(0);
    let slots: Vec<Mutex<Option<Vec<Res>>>> = batches.iter().map(|_| Mutex::new(None)).collect();
    std::thread::scope(|sc| {
        for _ in 0..jobs.max(1) {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, Ordering::SeqCst);
                if i >= batches.len() {
                    break;
                }
                *slots[i].lock().unwrap() = Some(check_batch(batches[i], &root, &base, &binary));
            });
        }
    });
    let wall = t0.elapsed();

    let (mut m, mut x, mut ms) = (0usize, 0usize, 0usize);
    let mut files = Vec::new();
    let mut bad = Vec::new();
    let mut total_ns: u128 = 0;
    for slot in &slots {
        for r in slot.lock().unwrap().take().unwrap() {
            match r.status {
                "match" => m += 1,
                "mismatch" => x += 1,
                _ => ms += 1,
            }
            println!("{:8} {}", r.status.to_uppercase(), r.rel);
            if r.status != "match" {
                bad.push(format!("{}\t{}\t{}", r.status, r.rel, r.info));
            }
            total_ns += r.parse_ns.unwrap_or(0);
            files.push(json!({"file": r.rel, "status": r.status, "parse_ns": r.parse_ns, "info": r.info}));
        }
    }
    let total = rels.len();
    let out = if shards == 1 { format!("{}.mismatch.txt", pkg) } else { format!("{}.{}.mismatch.txt", pkg, shard) };
    std::fs::write(&out, bad.join("\n") + if bad.is_empty() { "" } else { "\n" }).expect("write mismatch file");
    println!("{}: matched {}/{}, mismatch {}, missing {}", pkg, m, total, x, ms);
    let ok = total > 0 && m == total;
    println!("total parse time: {:.3} s (wall {:.3} s)", total_ns as f64 / 1e9, wall.as_secs_f64());
    println!("RESULT: {}", if ok { "PASS" } else { "FAIL" });
    if let Some(ev) = evidence {
        let bin = sha256_file(Path::new(&binary));
        let arc = archive.as_deref().and_then(|a| sha256_file(Path::new(a)));
        let j = json!({
            "package": pkg, "shard": shard, "shards": shards, "jobs": jobs,
            "result": if ok { "PASS" } else { "FAIL" },
            "counts": {"total": total, "match": m, "mismatch": x, "missing": ms},
            "tree_dump": {"bytes": bin.as_ref().map(|b| b.0), "sha256": bin.as_ref().map(|b| b.1.clone())},
            "archive": {"bytes": arc.as_ref().map(|b| b.0), "sha256": arc.as_ref().map(|b| b.1.clone())},
            "total_parse_ns": total_ns, "wall_ns": wall.as_nanos() as u64,
            "files": files,
        });
        std::fs::write(&ev, serde_json::to_string_pretty(&j).unwrap() + "\n").expect("write evidence");
    }
    std::process::exit(if ok { 0 } else { 1 });
}
