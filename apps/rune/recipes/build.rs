use std::{env, path::PathBuf, process::Command};

fn main() {
    if env::var_os("CARGO_FEATURE_NATIVE_SCRIPT").is_none()
        || env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32")
    {
        return;
    }
    let here = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("Cargo manifest directory"));
    let deps = here.join("browser/node_modules");
    for source in [
        "browser/native.js",
        "browser/sandbox.js",
        "browser/bun.lock",
        "browser/package.json",
    ] {
        println!("cargo:rerun-if-changed={source}");
    }
    let package =
        std::fs::read_to_string(here.join("browser/package.json")).expect("VibeShape package.json");
    let version = package
        .lines()
        .find_map(|line| line.trim().strip_prefix("\"packageManager\": \"bun@"))
        .and_then(|line| line.split('"').next())
        .expect("Pinned VibeShape Bun version");
    let bun = Command::new("bun")
        .arg("--version")
        .output()
        .expect("Install the VibeShape-pinned Bun version before building native recipe support");
    assert!(
        bun.status.success() && String::from_utf8_lossy(&bun.stdout).trim() == version,
        "Native recipe support requires Bun {version}, pinned in the repository package.json"
    );
    assert!(
        deps.join("sucrase/package.json").is_file(),
        "Run bun install --cwd apps/rune/recipes/browser --frozen-lockfile --ignore-scripts before building native recipe support"
    );
    let target = env::var("TARGET").expect("Cargo target");
    let host = env::var("HOST").expect("Cargo host");
    let extension = if target.contains("windows") {
        ".exe"
    } else {
        ""
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo output"))
        .join(format!("recipe-sandbox{extension}"));
    let mut command = Command::new("bun");
    command.current_dir(&here).env("NODE_PATH", &deps);
    command
        .args([
            "build",
            "browser/native.js",
            "--compile",
            "--minify",
            "--outfile",
        ])
        .arg(&out);
    if host != target {
        let bun_target = match target.as_str() {
            "aarch64-apple-darwin" => "bun-darwin-arm64",
            "x86_64-apple-darwin" => "bun-darwin-x64",
            "aarch64-unknown-linux-gnu" => "bun-linux-arm64",
            "x86_64-unknown-linux-gnu" => "bun-linux-x64",
            "aarch64-unknown-linux-musl" => "bun-linux-arm64-musl",
            "x86_64-unknown-linux-musl" => "bun-linux-x64-musl",
            "x86_64-pc-windows-gnu" | "x86_64-pc-windows-msvc" => "bun-windows-x64",
            _ => panic!("No native recipe sandbox bundle target for {target}"),
        };
        command.arg(format!("--target={bun_target}"));
    }
    let status = command.status().expect("Bun standalone recipe sandbox");
    assert!(
        status.success(),
        "The native recipe sandbox bundle could not be built"
    );
}
