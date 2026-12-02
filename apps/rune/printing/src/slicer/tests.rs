use std::io::Read;

use super::*;
use crate::{Mesh, PreparationSettings, Rotation, Triangle, prepare_print_meshes};

fn prepare_handoff(
    cache: &Path,
    application: &SlicerApplication,
    print: &PreparedPrint,
    launch: impl FnOnce(&SlicerApplication, &Path) -> io::Result<()>,
) -> Result<HandoffReceipt, HandoffError> {
    handoff_with(
        cache,
        application,
        PrintExportFormat::ThreeMf,
        |writer| print.export(PrintExportFormat::ThreeMf, writer),
        launch,
    )
}

fn executable(path: &Path) -> PathBuf {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"discovery fixture").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }
    path.canonicalize().unwrap()
}

fn slicer(path: &Path) -> SlicerApplication {
    SlicerApplication {
        id: SlicerId::PrusaSlicer,
        target: LaunchTarget::Executable(path.to_owned()),
    }
}

fn prepared(closed: bool) -> PreparedPrint {
    let [a, b, c, d] = [
        [2.0, 3.0, 17.0],
        [9.0, 3.0, 17.0],
        [2.0, 14.0, 17.0],
        [2.0, 3.0, 30.0],
    ];
    let mut triangles: [Triangle; 4] = [[a, c, b], [a, b, d], [b, c, d], [c, a, d]];
    if !closed {
        triangles[0] = [a, b, d];
    }
    prepare_print_meshes(
        &[Mesh {
            name: "Placed tetrahedron",
            triangles: &triangles,
        }],
        PreparationSettings {
            rotation: Rotation::ZERO,
            fins: None,
        },
    )
    .unwrap()
}

#[test]
fn discovers_known_targets_and_selects_default_or_explicit_application() {
    let directory = tempfile::tempdir().unwrap();
    let bin = directory.path().join("Path with spaces");
    let orca = executable(&bin.join("orca-slicer"));
    let bambu_override = executable(&directory.path().join("Custom Bambu"));
    executable(&bin.join("bambu-studio"));
    executable(&bin.join("cura"));
    let relative_path = Path::new("working-directory");
    let path = env::join_paths([bin.as_path(), relative_path]).unwrap();
    let mut applications = discover_with(Platform::Linux, Path::new("/unused"), |key| match key {
        "PATH" => Some(path.clone()),
        "VIBESHAPE_SLICER_BAMBU_STUDIO" => Some(bambu_override.clone().into()),
        "VIBESHAPE_SLICER_ORCA_SLICER" => Some("relative-override".into()),
        _ => None,
    });
    assert_eq!(
        applications.iter().map(|app| app.id).collect::<Vec<_>>(),
        [
            SlicerId::OrcaSlicer,
            SlicerId::BambuStudio,
            SlicerId::UltiMakerCura
        ],
    );
    assert!(matches!(&applications[0].target, LaunchTarget::Executable(path) if path == &orca));
    assert!(
        matches!(&applications[1].target, LaunchTarget::Executable(path) if path == &bambu_override)
    );
    applications.reverse();
    assert_eq!(
        select_application(&applications, None).unwrap().id,
        SlicerId::OrcaSlicer
    );
    assert_eq!(
        select_application(&applications, Some(SlicerId::BambuStudio))
            .unwrap()
            .id,
        SlicerId::BambuStudio
    );
    assert!(matches!(
        select_application(&applications, Some(SlicerId::PrusaSlicer)),
        Err(HandoffError::SlicerUnavailable(SlicerId::PrusaSlicer))
    ));
    assert!(matches!(
        select_application(&[], None),
        Err(HandoffError::NoInstalledSlicer)
    ));
}

#[test]
fn discovers_mac_bundles_and_windows_executables_without_shell_arguments() {
    let directory = tempfile::tempdir().unwrap();
    let home = directory.path().join("home");
    let system = directory.path().join("Applications");
    let bundle = home.join("Applications/Snapmaker Orca.app");
    executable(&bundle.join("Contents/MacOS/Snapmaker_Orca"));
    fs::write(bundle.join("Contents/Info.plist"), b"fixture").unwrap();
    executable(&system.join("BambuStudio.app/Contents/MacOS/BambuStudio"));
    let applications = discover_with(Platform::Mac, &system, |key| {
        (key == "HOME").then(|| home.as_os_str().to_os_string())
    });
    assert_eq!(applications.len(), 1);
    assert_eq!(applications[0].id, SlicerId::SnapmakerOrca);
    let file = directory.path().join("part & options.3mf");
    let bundle = bundle.canonicalize().unwrap();
    assert_eq!(
        invocation(&applications[0].target, &file),
        (
            Path::new("/usr/bin/open"),
            vec![OsStr::new("-a"), bundle.as_os_str(), file.as_os_str()]
        )
    );

    let program_files = directory.path().join("Program Files");
    let prusa = executable(&program_files.join("Prusa3D/PrusaSlicer/prusa-slicer.exe"));
    let fake_script = executable(&program_files.join("orca-slicer.cmd"));
    let applications = discover_with(Platform::Windows, &system, |key| match key {
        "ProgramFiles" => Some(program_files.clone().into()),
        "VIBESHAPE_SLICER_ORCA_SLICER" => Some(fake_script.clone().into()),
        _ => None,
    });
    assert_eq!(applications.len(), 1);
    assert_eq!(applications[0].id, SlicerId::PrusaSlicer);
    assert_eq!(
        invocation(&applications[0].target, &file),
        (prusa.as_path(), vec![file.as_os_str()])
    );
}

#[test]
fn hands_off_the_placed_3mf_to_a_fake_launcher() {
    let directory = tempfile::tempdir().unwrap();
    let cache = directory.path().join("private");
    let application = slicer(Path::new("/unused/slicer"));
    let receipt = prepare_handoff(&cache, &application, &prepared(true), |selected, path| {
        assert_eq!(selected.id, SlicerId::PrusaSlicer);
        assert!(path.starts_with(&cache));
        assert_eq!(path.extension().unwrap(), "3mf");
        let mut package = zip::ZipArchive::new(File::open(path)?).unwrap();
        let mut model = String::new();
        package
            .by_name("3D/3dmodel.model")
            .unwrap()
            .read_to_string(&mut model)?;
        let document = roxmltree::Document::parse(&model).unwrap();
        assert_eq!(
            document.root_element().attribute("unit"),
            Some("millimeter")
        );
        let vertices: Vec<_> = document
            .descendants()
            .filter(|node| node.has_tag_name("vertex"))
            .collect();
        assert_eq!(vertices.len(), 4);
        assert_eq!(
            vertices
                .iter()
                .filter(|vertex| vertex.attribute("z") == Some("0"))
                .count(),
            3
        );
        assert!(
            vertices
                .iter()
                .any(|vertex| vertex.attribute("z") == Some("13"))
        );
        assert!(
            document
                .descendants()
                .any(|node| node.attribute("name") == Some("Placed tetrahedron"))
        );
        assert_eq!(
            document
                .descendants()
                .filter(|node| node.has_tag_name("item"))
                .count(),
            1
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(path.metadata()?.permissions().mode() & 0o777, 0o600);
            assert_eq!(cache.metadata()?.permissions().mode() & 0o777, 0o700);
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(receipt.slicer, SlicerId::PrusaSlicer);
    assert!(receipt.path.is_file());
}

#[test]
fn launch_failure_preserves_the_file_and_invalid_geometry_never_launches() {
    let directory = tempfile::tempdir().unwrap();
    let cache = directory.path().join("private");
    let application = slicer(Path::new("/unused/slicer"));
    let failure = prepare_handoff(&cache, &application, &prepared(true), |_, _| {
        Err(io::Error::other("fake launch failure"))
    })
    .unwrap_err();
    let HandoffError::Launch { path, .. } = failure else {
        panic!("expected a recoverable launch failure");
    };
    let bytes = fs::read(&path).unwrap();
    assert!(bytes.starts_with(b"PK"));
    assert!(matches!(
        prepare_handoff(&cache, &application, &prepared(false), |_, _| panic!(
            "must not launch"
        )),
        Err(HandoffError::Export(_))
    ));
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(
        prune_cache(&cache, SystemTime::now()).unwrap(),
        (1, bytes.len() as u64)
    );
}

#[test]
fn cache_lock_limits_and_expiration_are_enforced_before_launch() {
    let directory = tempfile::tempdir().unwrap();
    let cache = directory.path().join("private");
    prepare_cache(&cache).unwrap();
    let application = slicer(Path::new("/unused/slicer"));
    let print = prepared(true);
    let lock = private_file(&cache.join("handoff.lock"), false).unwrap();
    lock.try_lock().unwrap();
    assert!(matches!(
        prepare_handoff(&cache, &application, &print, |_, _| panic!(
            "must not launch"
        )),
        Err(HandoffError::Busy)
    ));
    drop(lock);

    let first = cache.join("handoff-first");
    fs::create_dir(&first).unwrap();
    let retained = File::create(first.join(HANDOFF_FILENAME)).unwrap();
    retained.set_len(MAX_CACHE_BYTES - 64).unwrap();
    assert!(matches!(
        prepare_handoff(&cache, &application, &print, |_, _| panic!(
            "must not launch"
        )),
        Err(HandoffError::Export(_))
    ));
    assert_eq!(
        prune_cache(&cache, SystemTime::now()).unwrap(),
        (1, MAX_CACHE_BYTES - 64)
    );
    retained.set_len(1).unwrap();
    let now = SystemTime::now();
    let expired = now - RETENTION - Duration::from_secs(1);
    retained.set_modified(expired).unwrap();
    drop(retained);
    let unrelated = cache.join("unrelated");
    fs::create_dir(&unrelated).unwrap();
    let document = File::create(unrelated.join(HANDOFF_FILENAME)).unwrap();
    document.set_modified(expired).unwrap();
    assert_eq!(cache_budget(&cache, now).unwrap(), MAX_FILE_BYTES);
    assert!(!first.exists());
    assert!(unrelated.join(HANDOFF_FILENAME).exists());

    for index in 0..MAX_CACHE_FILES {
        let directory = cache.join(format!("handoff-{index}"));
        fs::create_dir(&directory).unwrap();
        File::create(directory.join(HANDOFF_FILENAME)).unwrap();
    }
    assert!(matches!(
        prepare_handoff(&cache, &application, &print, |_, _| panic!(
            "must not launch"
        )),
        Err(HandoffError::CacheFull)
    ));
}

#[test]
#[cfg(unix)]
fn launches_a_custom_executable_with_one_path_and_retains_actual_stl_and_3mf_bytes() {
    let directory = tempfile::tempdir().unwrap();
    let cache = directory.path().join("private cache");
    let script_path = directory.path().join("fake slicer & receiver");
    let path = executable(&script_path);
    fs::write(
        &path,
        br#"#!/bin/sh
[ "$#" -eq 1 ] || exit 17
printf '%s\n' "$1" > "$0.path"
cp "$1" "$0.bytes"
: > "$0.done"
"#,
    )
    .unwrap();
    let completion = path.with_extension("done");
    let captured_path = path.with_extension("path");
    let captured_bytes = path.with_extension("bytes");
    let print = prepared(true);
    let application = SlicerApplication::custom(&path).unwrap();
    assert_eq!(application.id, SlicerId::Custom);
    for format in [PrintExportFormat::Stl, PrintExportFormat::ThreeMf] {
        let receipt = handoff_with(
            &cache,
            &application,
            format,
            |writer| print.export(format, writer),
            launch,
        )
        .unwrap();
        let start = Instant::now();
        while !completion.exists() {
            assert!(
                start.elapsed() < Duration::from_secs(3),
                "fake slicer did not receive the path"
            );
            thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            fs::read_to_string(&captured_path).unwrap().trim_end(),
            receipt.path.to_str().unwrap()
        );
        let bytes = fs::read(&captured_bytes).unwrap();
        assert_eq!(bytes, fs::read(&receipt.path).unwrap());
        match format {
            PrintExportFormat::Stl => {
                assert_eq!(receipt.path.extension().unwrap(), "stl");
                let stl = stl_io::read_stl(&mut io::Cursor::new(bytes)).unwrap();
                assert_eq!(stl.faces.len(), 4);
                assert!(stl.vertices.iter().any(|vertex| vertex[2] == 13.));
            }
            PrintExportFormat::ThreeMf => {
                assert_eq!(receipt.path.extension().unwrap(), "3mf");
                let mut package = zip::ZipArchive::new(io::Cursor::new(bytes)).unwrap();
                assert!(package.by_name("3D/3dmodel.model").is_ok());
            }
        }
        fs::remove_file(&completion).unwrap();
    }
    assert!(matches!(
        SlicerApplication::custom(Path::new("fake")),
        Err(HandoffError::InvalidApplication(_))
    ));
    assert!(matches!(
        SlicerApplication::custom(&directory.path().join("missing executable")),
        Err(HandoffError::InvalidApplication(_))
    ));
}
