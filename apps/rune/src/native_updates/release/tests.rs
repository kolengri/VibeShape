use serde_json::{Value, json};

use super::*;

fn asset(tag: &str, name: &str) -> Value {
    json!({
        "name": name,
        "state": "uploaded",
        "size": 1_000_000,
        "digest": format!("sha256:{}", "c".repeat(64)),
        "browser_download_url": format!("https://github.com/kolengri/VibeShape/releases/download/{tag}/{name}")
    })
}

fn row(tag: &str, assets: &[Value]) -> Value {
    json!({"tag_name": tag, "draft": false, "prerelease": false, "assets": assets})
}

#[test]
fn first_rune_release_matches_all_three_packaged_installers() {
    let tag = "rune-v0.1.0";
    let targets = [
        (Platform::MacArm64, "VibeShape-Rune-0.1.0-mac-arm64.dmg"),
        (Platform::MacX64, "VibeShape-Rune-0.1.0-mac-x64.dmg"),
        (Platform::WindowsX64, "VibeShape-Rune-0.1.0-win-x64.zip"),
    ];
    let assets: Vec<_> = targets.iter().map(|(_, file)| asset(tag, file)).collect();
    let releases = serde_json::to_vec(&[row(tag, &assets)]).unwrap();
    for (platform, file) in targets {
        let update = select(&releases, &Version::new(0, 0, 9), platform)
            .unwrap()
            .unwrap();
        assert_eq!(update.version, Version::new(0, 1, 0));
        assert_eq!(update.file_name, file);
        assert_eq!(update.size, 1_000_000);
        assert_eq!(update.sha256, "c".repeat(64));
        assert!(update.valid_for(platform));
        assert!(update.download_url.ends_with(&format!("/{tag}/{file}")));
        assert_eq!(
            select(&releases, &Version::new(0, 1, 0), platform),
            Ok(None)
        );
    }
}

#[test]
fn chooses_the_highest_stable_rune_version_with_this_platform_asset() {
    let version = Version::parse("0.1.0").unwrap();
    let mut draft = row(
        "rune-v9.0.0",
        &[asset("rune-v9.0.0", "VibeShape-Rune-9.0.0-mac-arm64.dmg")],
    );
    draft["draft"] = true.into();
    let mut prerelease = row(
        "rune-v8.0.0",
        &[asset("rune-v8.0.0", "VibeShape-Rune-8.0.0-mac-arm64.dmg")],
    );
    prerelease["prerelease"] = true.into();
    let releases = serde_json::to_vec(&[
        row(
            "desktop-v99.0.0",
            &[asset(
                "desktop-v99.0.0",
                "VibeShape-Rune-99.0.0-mac-arm64.dmg",
            )],
        ),
        row(
            "rune-v4.0.0",
            &[asset("rune-v4.0.0", "VibeShape-Rune-4.0.0-win-x64.zip")],
        ),
        row(
            "rune-v0.10.0",
            &[
                asset("rune-v0.10.0", "VibeShape-Rune-0.10.0-mac-arm64.dmg"),
                asset("rune-v0.10.0", "VibeShape-Rune-0.10.0-mac-x64.dmg"),
            ],
        ),
        row(
            "rune-v0.2.0",
            &[asset("rune-v0.2.0", "VibeShape-Rune-0.2.0-mac-arm64.dmg")],
        ),
        draft,
        prerelease,
    ])
    .unwrap();
    let arm = select(&releases, &version, Platform::MacArm64)
        .unwrap()
        .unwrap();
    assert_eq!(arm.version, Version::parse("0.10.0").unwrap());
    assert_eq!(
        arm.download_url,
        "https://github.com/kolengri/VibeShape/releases/download/rune-v0.10.0/VibeShape-Rune-0.10.0-mac-arm64.dmg"
    );
    assert_eq!(
        arm.release_url,
        "https://github.com/kolengri/VibeShape/releases/tag/rune-v0.10.0"
    );
    assert!(
        select(&releases, &version, Platform::MacX64)
            .unwrap()
            .unwrap()
            .download_url
            .ends_with("-mac-x64.dmg")
    );
    assert_eq!(
        select(&releases, &version, Platform::WindowsX64)
            .unwrap()
            .unwrap()
            .version
            .major,
        4
    );
    assert_eq!(
        select(&releases, &arm.version, Platform::MacArm64),
        Ok(None)
    );
}

#[test]
fn ignores_wrong_urls_missing_digests_unfinished_assets_and_ambiguous_names() {
    let tag = "rune-v1.2.0";
    let valid = asset(tag, "VibeShape-Rune-1.2.0-win-x64.zip");
    let installed = Version::new(1, 0, 0);
    for (field, value) in [
        (
            "browser_download_url",
            json!("https://github.com/unrelated/VibeShape/asset.zip"),
        ),
        ("digest", Value::Null),
        ("state", json!("starter")),
        ("size", json!(0)),
    ] {
        let mut candidate = valid.clone();
        candidate[field] = value;
        let releases = serde_json::to_vec(&[row(tag, &[candidate])]).unwrap();
        assert_eq!(
            select(&releases, &installed, Platform::WindowsX64),
            Ok(None),
            "{field}"
        );
    }
    let duplicates = serde_json::to_vec(&[row(tag, &[valid.clone(), valid])]).unwrap();
    assert_eq!(
        select(&duplicates, &installed, Platform::WindowsX64),
        Ok(None)
    );
    assert_eq!(
        select(b"not JSON", &installed, Platform::WindowsX64),
        Err(Error::InvalidMetadata)
    );
    assert_eq!(
        select(
            &vec![b' '; (MAX_METADATA + 1) as usize],
            &installed,
            Platform::WindowsX64
        ),
        Err(Error::InvalidMetadata)
    );
}

#[test]
fn packaged_marker_is_local_to_the_rune_application() {
    let root = tempfile::tempdir().unwrap();
    let mac = root.path().join("VibeShape Rune.app/Contents");
    let executable = mac.join("MacOS/VibeShape");
    fs::create_dir_all(mac.join("Resources")).unwrap();
    assert!(!Platform::MacArm64.packaged(&executable));
    fs::write(mac.join("Resources/rune-release"), "rune-release\n").unwrap();
    assert!(Platform::MacArm64.packaged(&executable));
    assert!(!Platform::MacArm64.packaged(&root.path().join("vibeshape-rune")));
    let win = root.path().join("VibeShape.exe");
    fs::write(root.path().join("rune-release"), "other-edition\n").unwrap();
    assert!(!Platform::WindowsX64.packaged(&win));
    fs::write(root.path().join("rune-release"), "rune-release\n").unwrap();
    assert!(Platform::WindowsX64.packaged(&win));
    assert!(!Platform::WindowsX64.packaged(&root.path().join("vibeshape-automation.exe")));
}

#[test]
fn failed_startup_checks_back_off_and_manual_checks_bypass_the_interval() {
    let directory = tempfile::tempdir().unwrap();
    let root = Some(directory.path());
    let version = "0.1.0";
    let check =
        |now, automatic| scheduled_check(root, version, automatic, now, || Ok::<_, ()>("fixture"));
    let another_instance = lock(directory.path()).unwrap();
    assert_eq!(check(9_999, true), None);
    drop(another_instance);
    assert_eq!(
        scheduled_check(root, version, true, 10_000, || Err::<(), _>("offline")),
        Some(Err("offline"))
    );
    assert_eq!(check(10_001, true), None);
    assert_eq!(check(17_200, true), Some(Ok("fixture")));
    assert_eq!(check(17_201, true), None);
    assert_eq!(check(17_201, false), Some(Ok("fixture")));
    assert_eq!(check(103_600, true), None);
    assert_eq!(check(103_601, true), Some(Ok("fixture")));
    assert_eq!(
        scheduled_check(root, "0.1.1", true, 103_602, || Ok::<_, ()>("new version")),
        Some(Ok("new version"))
    );
    assert_eq!(
        scheduled_check(None, version, true, 10_000, || Ok::<_, ()>("fixture")),
        None
    );
}
