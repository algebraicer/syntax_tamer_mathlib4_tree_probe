//! Compares the evidence of Lean (ground truth) and of the port, per package.
//!
//! usage: compare_evidence <lean-toolchain-file>
//! The release tags are resolved from the toolchain (same as the `plan` job of the workflows), both
//! `evidence.tar.zst` files are downloaded and extracted (needs `git`, `curl`, `tar` with zstd), and the
//! comparison table is printed.
//! exit codes: 0 = printed, 2 = missing/inconsistent evidence or bad input

use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

const TRUTH_REPO: &str = "algebraicer/mathlib4_syntax_tree";
const PORT_REPO: &str = "algebraicer/syntax_tamer_mathlib4_tree_probe";

fn die(msg: String) -> ! {
    eprintln!("error: {}", msg);
    std::process::exit(2);
}

fn run(cmd: &mut Command) -> Vec<u8> {
    let out = cmd.output().unwrap_or_else(|e| die(format!("{:?}: {}", cmd, e)));
    if !out.status.success() {
        die(format!("{:?} failed: {}", cmd, String::from_utf8_lossy(&out.stderr).trim()));
    }
    out.stdout
}

/// Returns (version, first 10 chars of the Mathlib commit).
fn resolve(toolchain: &str) -> (String, String) {
    let tc: String = std::fs::read_to_string(toolchain)
        .unwrap_or_else(|e| die(format!("{}: {}", toolchain, e)))
        .split_whitespace()
        .collect();
    let ver = tc.rsplit(':').next().unwrap_or("").to_string();
    if !ver.starts_with('v') || !ver[1..].starts_with(|c: char| c.is_ascii_digit()) {
        die(format!("unexpected lean-toolchain: {}", tc));
    }
    let out = run(Command::new("git").args([
        "ls-remote",
        "https://github.com/leanprover-community/mathlib4.git",
        &format!("refs/tags/{}", ver),
        &format!("refs/tags/{}^{{}}", ver),
    ]));
    let (mut peeled, mut plain) = (None, None);
    for line in String::from_utf8_lossy(&out).lines() {
        let mut it = line.split_whitespace();
        if let (Some(sha), Some(r)) = (it.next(), it.next()) {
            if r.ends_with("^{}") {
                peeled = Some(sha.to_string());
            } else {
                plain = Some(sha.to_string());
            }
        }
    }
    let sha = peeled.or(plain).unwrap_or_else(|| die(format!("Mathlib tag not found: {}", ver)));
    if sha.len() != 40 || !sha.chars().all(|c| c.is_ascii_hexdigit()) {
        die(format!("bad sha: {}", sha));
    }
    (ver, sha[..10].to_string())
}

fn fetch(repo: &str, tag: &str, work: &Path, name: &str) -> PathBuf {
    let archive = work.join(format!("{}.tar.zst", name));
    let dir = work.join(name);
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| die(format!("{}: {}", dir.display(), e)));
    let url = format!("https://github.com/{}/releases/download/{}/evidence.tar.zst", repo, tag);
    run(Command::new("curl").args(["-sSfL", "-o"]).arg(&archive).arg(&url));
    run(Command::new("tar").arg("--zstd").arg("-xf").arg(&archive).arg("-C").arg(&dir));
    dir
}

fn load(dir: &Path) -> BTreeMap<String, Value> {
    let rd = std::fs::read_dir(dir).unwrap_or_else(|e| die(format!("{}: {}", dir.display(), e)));
    let mut m = BTreeMap::new();
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().map_or(true, |x| x != "json") {
            continue;
        }
        let s = std::fs::read_to_string(&p).unwrap_or_else(|e| die(format!("{}: {}", p.display(), e)));
        let v: Value = serde_json::from_str(&s).unwrap_or_else(|e| die(format!("{}: {}", p.display(), e)));
        let pkg = v
            .get("package")
            .and_then(Value::as_str)
            .unwrap_or_else(|| die(format!("{}: missing `package`", p.display())))
            .to_string();
        m.insert(pkg, v);
    }
    m
}

fn u64_at(v: &Value, path: &[&str], ctx: &str) -> u64 {
    let mut cur = v;
    for k in path {
        cur = cur.get(*k).unwrap_or_else(|| die(format!("{}: missing `{}`", ctx, path.join("."))));
    }
    cur.as_u64().unwrap_or_else(|| die(format!("{}: `{}` is not a number", ctx, path.join("."))))
}

fn compare(t: &BTreeMap<String, Value>, p: &BTreeMap<String, Value>) {
    if t.keys().ne(p.keys()) {
        die(format!(
            "package sets differ: lean={:?} port={:?}",
            t.keys().collect::<Vec<_>>(),
            p.keys().collect::<Vec<_>>()
        ));
    }
    let mut lean_env: Vec<u64> = t.iter().map(|(k, v)| u64_at(v, &["mathlib_dir", "bytes"], k)).collect();
    lean_env.sort();
    lean_env.dedup();
    if lean_env.len() != 1 {
        die(format!("lean mathlib_dir.bytes differs between packages: {:?}", lean_env));
    }
    let le = lean_env[0] as f64;

    println!(
        "{:<18}{:>11}{:>10}{:>7}{:>13}{:>13}{:>7}",
        "package", "lean_s", "port_s", "time", "lean_env_GB", "port_env_MB", "env"
    );
    let (mut tl, mut tp) = (0u64, 0u64);
    for (k, tv) in t {
        let pv = &p[k];
        let a = u64_at(tv, &["total_parse_ns"], k);
        let b = u64_at(pv, &["total_parse_ns"], k);
        let pe = u64_at(pv, &["tree_dump", "bytes"], k) + u64_at(pv, &["archive", "bytes"], k);
        tl += a;
        tp += b;
        println!(
            "{:<18}{:>11.2}{:>10.2}{:>6.0}x{:>13.3}{:>13.1}{:>6.0}x",
            k,
            a as f64 / 1e9,
            b as f64 / 1e9,
            a as f64 / b as f64,
            le / 1e9,
            pe as f64 / 1e6,
            le / pe as f64
        );
    }
    println!(
        "{:<18}{:>11.2}{:>10.2}{:>6.0}x",
        "TOTAL",
        tl as f64 / 1e9,
        tp as f64 / 1e9,
        tl as f64 / tp as f64
    );
    println!();
    println!("port_env = tree_dump.bytes + archive.bytes of that package; lean_env = mathlib_dir.bytes (same for all packages)");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        die("usage: compare_evidence <lean-toolchain-file>".into());
    }
    let (ver, short) = resolve(&args[1]);
    let truth_tag = format!("mathlib-{}-{}-syntax-tree-truth", ver, short);
    let verify_tag = format!("mathlib-{}-{}-syntax-tree-verify", ver, short);
    println!("lean: {}/{}\nport: {}/{}\n", TRUTH_REPO, truth_tag, PORT_REPO, verify_tag);

    let work = std::env::temp_dir().join(format!("compare_evidence.{}", std::process::id()));
    std::fs::create_dir_all(&work).unwrap_or_else(|e| die(format!("{}: {}", work.display(), e)));
    let t = fetch(TRUTH_REPO, &truth_tag, &work, "truth");
    let p = fetch(PORT_REPO, &verify_tag, &work, "port");
    let (tm, pm) = (load(&t), load(&p));
    let _ = std::fs::remove_dir_all(&work);
    compare(&tm, &pm);
}
