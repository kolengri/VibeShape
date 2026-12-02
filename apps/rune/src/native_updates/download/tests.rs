use super::*;
use semver::Version;

const PLATFORM: Platform = Platform::MacArm64;
const CDN: &str =
    "https://release-assets.githubusercontent.com/github-production-release-asset/42?sig=fixture";

fn update() -> Update {
    let file_name = "VibeShape-Rune-0.1.0-mac-arm64.dmg";
    let root = "https://github.com/kolengri/VibeShape/releases";
    Update {
        version: Version::new(0, 1, 0),
        file_name: file_name.into(),
        size: 3,
        sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        download_url: format!("{root}/download/rune-v0.1.0/{file_name}"),
        release_url: format!("{root}/tag/rune-v0.1.0"),
    }
}

fn response(bytes: &[u8]) -> Response<Body> {
    Response::new(Body::builder().data(bytes.to_vec()))
}

fn moved(location: &str) -> Response<Body> {
    Response::builder()
        .status(302)
        .header("Location", location)
        .body(Body::builder().data(Vec::<u8>::new()))
        .unwrap()
}

fn siblings(dir: &Path) -> Vec<PathBuf> {
    dir.read_dir().unwrap().map(|e| e.unwrap().path()).collect()
}

#[test]
fn selected_destination_receives_only_verified_bytes_after_trusted_redirect() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chosen name.dmg");
    let destination = Destination::selected(&path).unwrap();
    let control = Control::default();
    let update = update();
    let mut seen = Vec::new();
    let mut progress = Vec::new();
    let result = transfer(
        &update,
        PLATFORM,
        &destination,
        &control,
        |percent| {
            progress.push(percent);
            assert!(!path.exists());
        },
        |url, budget| {
            assert!(budget <= TRANSFER_BUDGET);
            seen.push(url.to_owned());
            if url == update.download_url {
                Ok(moved(CDN))
            } else {
                assert_eq!(url, CDN);
                Ok(response(b"abc"))
            }
        },
    );
    assert_eq!(result, Ok(()));
    assert!(!control.cancel());
    assert_eq!(seen, [update.download_url, CDN.into()]);
    assert_eq!(progress, [100]);
    assert_eq!(fs::read(&path).unwrap(), b"abc");
    assert_eq!(siblings(dir.path()), [path]);
}

#[test]
fn inconsistent_or_interrupted_stream_preserves_previous_file_and_cleans_partial() {
    struct Interrupted;
    impl Read for Interrupted {
        fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
            Err(io::Error::from(io::ErrorKind::ConnectionReset))
        }
    }
    let mut length = response(b"abc");
    length
        .headers_mut()
        .insert("content-length", "7".parse().unwrap());
    let mut malformed = response(b"abc");
    malformed
        .headers_mut()
        .insert("content-length", "none".parse().unwrap());
    let mut encoded = response(b"abc");
    encoded
        .headers_mut()
        .insert("content-encoding", "gzip".parse().unwrap());
    let interrupted = Response::new(Body::builder().reader(Interrupted));
    for (reply, expected) in [
        (response(b"ab"), Failure::Integrity),
        (response(b"abcd"), Failure::Integrity),
        (response(b"ABC"), Failure::Integrity),
        (length, Failure::Integrity),
        (malformed, Failure::Integrity),
        (encoded, Failure::Response),
        (interrupted, Failure::Network),
    ] {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("existing.dmg");
        let dest = Destination::selected(&path).unwrap();
        fs::write(&path, b"previous").unwrap();
        let mut reply = Some(reply);
        let result = transfer(
            &update(),
            PLATFORM,
            &dest,
            &Control::default(),
            |_| {},
            |_, _| Ok(reply.take().unwrap()),
        );
        assert_eq!(result, Err(expected));
        assert_eq!(fs::read(&path).unwrap(), b"previous");
        assert_eq!(siblings(dir.path()), [path]);
    }
}

#[test]
fn cancellation_before_request_or_mid_stream_discards_partial_and_preserves_original() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("existing.dmg");
    let dest = Destination::selected(&path).unwrap();
    fs::write(&path, b"original").unwrap();
    let control = Control::default();
    control.cancel();
    assert_eq!(
        transfer(
            &update(),
            PLATFORM,
            &dest,
            &control,
            |_| panic!(),
            |_, _| panic!()
        ),
        Err(Failure::Cancelled)
    );
    let control = Control::default();
    let mut release = update();
    let bytes = vec![47; 160_000];
    release.size = bytes.len() as u64;
    release.sha256 = format!("{:x}", Sha256::digest(&bytes));
    let mut progress = Vec::new();
    let result = transfer(
        &release,
        PLATFORM,
        &dest,
        &control,
        |percent| {
            progress.push(percent);
            assert!(percent < 100);
            assert_eq!(siblings(dir.path()).len(), 2);
            control.cancel();
        },
        |_, _| Ok(response(&bytes)),
    );
    assert_eq!(result, Err(Failure::Cancelled));
    assert_eq!(progress.len(), 1);
    assert_eq!(fs::read(&path).unwrap(), b"original");
    assert_eq!(siblings(dir.path()), [path]);
}

#[test]
fn competing_writer_claims_selected_name_after_size_hash_and_sync_before_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chosen.dmg");
    let dest = Destination::selected(&path).unwrap();
    let control = Control::default();
    let verified = receive_verified(
        &update(),
        PLATFORM,
        &dest,
        &control,
        |_| {},
        |_, _| Ok(response(b"abc")),
    )
    .unwrap();
    assert_eq!(fs::read(verified.path()).unwrap(), b"abc");
    assert!(!path.exists());

    // Interpose at the stage/publish boundary, when all download validation is already over.
    std::thread::scope(|scope| {
        scope.spawn(|| {
            fs::File::create_new(&path)
                .unwrap()
                .write_all(b"competing writer")
                .unwrap()
        });
    });
    assert_eq!(
        dest.publish(verified, &control),
        Err(Failure::Occupied(path.clone()))
    );
    assert_eq!(fs::read(&path).unwrap(), b"competing writer");
    assert_eq!(siblings(dir.path()), [path]);
}

#[cfg(unix)]
#[test]
fn symlink_interposed_at_publication_is_preserved_including_its_target() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("chosen.dmg");
    let target = dir.path().join("another file");
    fs::write(&target, b"existing content").unwrap();
    let destination = Destination::selected(&path).unwrap();
    let control = Control::default();
    let verified = receive_verified(
        &update(),
        PLATFORM,
        &destination,
        &control,
        |_| {},
        |_, _| Ok(response(b"abc")),
    )
    .unwrap();
    std::os::unix::fs::symlink(&target, &path).unwrap();
    assert_eq!(
        destination.publish(verified, &control),
        Err(Failure::Occupied(path.clone()))
    );
    assert_eq!(fs::read_link(path).unwrap(), target);
    assert_eq!(fs::read(target).unwrap(), b"existing content");
    assert_eq!(siblings(dir.path()).len(), 2);
}

#[test]
fn transfer_checks_the_initial_descriptor_and_rejects_untrusted_or_repeated_redirects() {
    let dir = tempfile::tempdir().unwrap();
    let dest = Destination::selected(&dir.path().join("chosen.dmg")).unwrap();
    let control = Control::default();
    let mut release = update();
    release.download_url = CDN.into();
    assert_eq!(
        transfer(
            &release,
            PLATFORM,
            &dest,
            &control,
            |_| panic!(),
            |_, _| panic!()
        ),
        Err(Failure::Response)
    );
    for location in [
        "https://release-assets.githubusercontent.com.example.org/download",
        "http://release-assets.githubusercontent.com/download",
        "https://release-assets.githubusercontent.com:8443/download",
        "https://user:pass@release-assets.githubusercontent.com/download",
        "https://release-assets.githubusercontent.com/download#fragment",
        "/another/github/path",
        CDN,
    ] {
        let mut requests = Vec::new();
        let result = transfer(
            &update(),
            PLATFORM,
            &dest,
            &control,
            |_| panic!(),
            |url, _| {
                requests.push(url.to_owned());
                Ok(moved(location))
            },
        );
        assert_eq!(result, Err(Failure::Response), "{location}");
        assert_eq!(
            requests.len(),
            if location == CDN { 2 } else { 1 },
            "{location}"
        );
    }
    assert!(siblings(dir.path()).is_empty());
}
