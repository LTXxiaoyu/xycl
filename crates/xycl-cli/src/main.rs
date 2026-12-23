use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use xycl_core::download::DownloadEvent;
use xycl_core::install::{install_from_raw, InstallOptions};

fn main() {
    if let Err(e) = run() {
        eprintln!("xycl: {}", e);
        std::process::exit(1);
    }
}

fn print_help() {
    println!("xycl {}", xycl_core::CORE_VERSION);
    println!("用法:");
    println!("  xycl versions                      列出版本清单前 12 项");
    println!("  xycl install [选项]               安装指定版本");
    println!("选项:");
    println!("  --game-dir <目录>                 游戏目录（默认 ./game）");
    println!("  --version <id>                    版本，默认 26.4");
    println!("  --workers <n>                     下载并发，默认 16");
    println!("  --no-assets                       不下载资源对象");
}

fn run() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first().map(|s| s.as_str()) else {
        print_help();
        return Ok(());
    };
    match cmd {
        "versions" => list_versions(),
        "install" => install(&args[1..]),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => Err(format!("unknown command: {}", other)),
    }
}

fn list_versions() -> Result<(), String> {
    let agent = xycl_core::http::agent();
    let manifest =
        xycl_core::manifest::fetch_manifest(&agent).map_err(|e| e.to_string())?;
    println!(
        "latest release: {}",
        manifest.latest_release().unwrap_or("?")
    );
    for v in manifest.versions.iter().take(12) {
        println!(
            "{:<12} {:<10} {}",
            v.id,
            v.version_type,
            v.release_time.clone().unwrap_or_default()
        );
    }
    Ok(())
}

fn install(args: &[String]) -> Result<(), String> {
    let mut game_dir = PathBuf::from("game");
    let mut version_id = "26.4".to_string();
    let mut workers: usize = 16;
    let mut include_assets = true;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--game-dir" => {
                i += 1;
                game_dir = PathBuf::from(
                    args.get(i).ok_or_else(|| "--game-dir requires a value".to_string())?,
                );
            }
            "--version" => {
                i += 1;
                version_id = args
                    .get(i)
                    .ok_or_else(|| "--version requires a value".to_string())?
                    .clone();
            }
            "--workers" => {
                i += 1;
                workers = args
                    .get(i)
                    .ok_or_else(|| "--workers requires a value".to_string())?
                    .parse()
                    .map_err(|_| "invalid --workers value".to_string())?;
            }
            "--no-assets" => include_assets = false,
            other => return Err(format!("unknown option: {}", other)),
        }
        i += 1;
    }
    let agent = xycl_core::http::agent();
    let manifest =
        xycl_core::manifest::fetch_manifest(&agent).map_err(|e| e.to_string())?;
    let entry = manifest
        .find(&version_id)
        .ok_or_else(|| format!("version not found in manifest: {}", version_id))?;
    eprintln!("fetching version json: {}", entry.url);
    let raw = xycl_core::manifest::fetch_version_raw(&agent, &entry.url)
        .map_err(|e| e.to_string())?;
    let options = InstallOptions {
        workers,
        include_assets,
        ..Default::default()
    };
    let counter = AtomicUsize::new(0);
    let progress = |phase: &str, event: &DownloadEvent| {
        let n = counter.fetch_add(1, Ordering::Relaxed) + 1;
        if event.error.is_some() || n % 250 == 0 || n == event.total {
            eprintln!(
                "[{}] {}/{} {}{}",
                phase,
                event.done,
                event.total,
                event.path.display(),
                event
                    .error
                    .as_ref()
                    .map(|e| format!(" ERROR: {}", e))
                    .unwrap_or_default()
            );
        }
    };
    let report =
        install_from_raw(&game_dir, &raw, &options, Some(&progress)).map_err(|e| e.to_string())?;
    println!("version: {}", report.version);
    println!("libraries: {}", report.libraries);
    println!("assets: {}", report.assets);
    println!(
        "downloaded: {}, skipped: {}, failed: {}",
        report.downloaded,
        report.skipped,
        report.failed.len()
    );
    if !report.failed.is_empty() {
        for f in report.failed.iter().take(20) {
            eprintln!("FAIL {}", f);
        }
        return Err(format!("{} files failed", report.failed.len()));
    }
    Ok(())
}
