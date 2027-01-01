//! Run with cargo run --release --no-default-features --example scan_benchmark.
use devclean::{
    model::Config,
    scanner::{self, Control},
    storage::{ConfigChange, PageRequest, Store},
};
use std::{
    collections::HashSet,
    fs,
    os::unix::fs::{MetadataExt, symlink},
    path::Path,
    thread,
    time::{Duration, Instant},
};

fn main() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("workspace");
    fs::create_dir(&root).unwrap();
    let mixed = std::env::args().any(|arg| arg == "--mixed");
    let projects = if mixed { 100 } else { 1000 };
    for i in 0..projects {
        let dir = root.join(format!("project-{i}"));
        fs::create_dir(&dir).unwrap();
        if mixed {
            for name in [
                "package.json",
                "pnpm-lock.yaml",
                "Cargo.toml",
                "pyproject.toml",
                ".venv/pyvenv.cfg",
                "target/.rustc_info.json",
            ] {
                let path = dir.join(name);
                fs::create_dir_all(path.parent().unwrap()).unwrap();
                fs::write(path, b"{}").unwrap();
            }
            let deps = dir.join("node_modules/.pnpm/lib@1/node_modules/lib");
            let env = dir.join(".venv/lib/python/site-packages");
            let build = dir.join("target/debug/deps");
            for path in [&deps, &env, &build] {
                fs::create_dir_all(path).unwrap()
            }
            symlink(".pnpm/lib@1/node_modules/lib", dir.join("node_modules/lib")).unwrap();
            fs::hard_link(dir.join("package.json"), deps.join("package.json")).unwrap();
            for j in 0..333 {
                fs::write(deps.join(format!("module-{j}.js")), b"module.exports = {}").unwrap();
                fs::write(env.join(format!("module-{j}.py")), b"pass").unwrap();
                fs::write(build.join(format!("lib-{j}.o")), [0; 1024]).unwrap();
            }
        } else {
            for j in 0..100 {
                let path = dir.join(if j == 0 {
                    "package.json".into()
                } else {
                    format!("file-{j}")
                });
                fs::write(path, b"{}").unwrap();
            }
        }
    }
    let (allocated, apparent) = measure(&root, &mut HashSet::new());
    let cfg = Config::for_root(&root).unwrap();
    let start = Instant::now();
    let report = scanner::scan(&cfg, &Control::default(), |_| {}).unwrap();
    let elapsed = start.elapsed();
    assert_eq!(report.summary.size.allocated, allocated);
    assert_eq!(report.summary.size.apparent, apparent);
    assert_eq!(report.summary.projects.len(), projects);
    if mixed {
        assert_eq!(report.summary.candidates.len(), projects * 3)
    }
    println!(
        "{} files, {} directories, {} allocated bytes, {} apparent bytes, scan {:?}",
        report.summary.files, report.summary.directories, allocated, apparent, elapsed
    );
    let path = tmp.path().join("bench.sqlite");
    let mut store = Store::open(&path).unwrap();
    store
        .update_config(0, ConfigChange::Approve(cfg.roots.clone()))
        .unwrap();
    let start = Instant::now();
    let saved = store.save_scan(report).unwrap();
    println!(
        "Save {:?}, database {} bytes, summary JSON {} bytes",
        start.elapsed(),
        fs::metadata(&path).unwrap().len(),
        serde_json::to_vec(&saved).unwrap().len()
    );
    let start = Instant::now();
    let page = store
        .children(saved.id, Some(0), &PageRequest::default())
        .unwrap();
    println!(
        "First page {:?}, {} entries, {} bytes",
        start.elapsed(),
        page.items.len(),
        serde_json::to_vec(&page).unwrap().len()
    );
    let start = Instant::now();
    let history = store.history().unwrap();
    println!(
        "History {:?}, {} bytes",
        start.elapsed(),
        serde_json::to_vec(&history).unwrap().len()
    );
    let start = Instant::now();
    let _ = store.search(saved.id, "no-match").unwrap();
    println!("Search miss {:?}", start.elapsed());
    let control = Control::default();
    thread::scope(|scope| {
        let worker = scope.spawn(|| {
            let result = scanner::scan(&cfg, &control, |_| {});
            assert_eq!(result.err().unwrap(), "Scan cancelled");
            Instant::now()
        });
        thread::sleep(Duration::from_millis(5));
        let at = Instant::now();
        control.cancel().unwrap();
        println!(
            "Cancellation latency {:?}",
            worker.join().unwrap().duration_since(at)
        );
    });
}

fn measure(path: &Path, seen: &mut HashSet<(u64, u64)>) -> (u64, u64) {
    let stat = fs::symlink_metadata(path).unwrap();
    if stat.is_symlink() || !seen.insert((stat.dev(), stat.ino())) {
        return (0, 0);
    }
    let mut allocated = stat.blocks() * 512;
    let mut apparent = stat.len();
    if stat.is_dir() {
        for child in fs::read_dir(path).unwrap() {
            let (a, b) = measure(&child.unwrap().path(), seen);
            allocated += a;
            apparent += b;
        }
    }
    (allocated, apparent)
}
