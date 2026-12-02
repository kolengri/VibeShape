use std::{
    io::{Read, Write},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use crate::{Error, MAX_BYTES, Recipe};

#[cfg(windows)]
const EXECUTABLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/recipe-sandbox.exe"));
#[cfg(not(windows))]
const EXECUTABLE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/recipe-sandbox"));

#[derive(Clone, Default)]
pub struct Run(Arc<AtomicBool>);

impl Run {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    pub fn result(&self, source: &str) -> Result<Recipe, Error> {
        if source.len() > MAX_BYTES {
            return Err(Error("The script exceeds 2 MiB".into()));
        }
        let cancelled = || self.0.load(Ordering::Relaxed);
        if cancelled() {
            return Err(Error("Script cancelled".into()));
        }
        let folder = tempfile::tempdir().map_err(io_error)?;
        let executable = folder.path().join(if cfg!(windows) {
            "sandbox.exe"
        } else {
            "sandbox"
        });
        std::fs::write(&executable, EXECUTABLE).map_err(io_error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700))
                .map_err(io_error)?;
        }
        if cancelled() {
            return Err(Error("Script cancelled".into()));
        }
        let mut command = Command::new(executable);
        command
            .current_dir(folder.path())
            .env_clear()
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut process = command.spawn().map_err(io_error)?;
        let mut input = process.stdin.take().expect("piped input");
        let output = process.stdout.take().expect("piped output");
        let deadline = Instant::now() + Duration::from_secs(20);
        let bytes = std::thread::scope(|scope| {
            let writer = scope.spawn(move || {
                let _ = input.write_all(source.as_bytes());
            });
            let reader = scope.spawn(move || {
                let mut bytes = Vec::new();
                output
                    .take((MAX_BYTES + 2) as u64)
                    .read_to_end(&mut bytes)
                    .map(|_| bytes)
            });
            let result = loop {
                if cancelled() || Instant::now() >= deadline {
                    break Err(Error(
                        if cancelled() {
                            "Script cancelled"
                        } else {
                            "The script worker timed out"
                        }
                        .into(),
                    ));
                }
                match process.try_wait() {
                    Ok(Some(status)) if status.success() => break Ok(()),
                    Ok(Some(_)) => {
                        break Err(Error("The script worker stopped unexpectedly".into()));
                    }
                    Ok(None) => std::thread::sleep(Duration::from_millis(12)),
                    Err(error) => break Err(io_error(error)),
                }
            };
            if result.is_err() {
                let _ = process.kill();
                let _ = process.wait();
            }
            writer
                .join()
                .map_err(|_| Error("The script input stopped".into()))?;
            let bytes = reader
                .join()
                .map_err(|_| Error("The script output stopped".into()))?
                .map_err(io_error)?;
            result.map(|()| bytes)
        })?;
        match bytes.split_first() {
            Some((b'0', output)) if output.len() <= MAX_BYTES => Recipe::from_json(output),
            Some((b'1', error)) if error.len() <= 2048 => {
                Err(Error(String::from_utf8_lossy(error).into_owned()))
            }
            _ => Err(Error("Invalid script worker response".into())),
        }
    }
}

fn io_error(error: std::io::Error) -> Error {
    Error(format!("The recipe sandbox could not run: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_script_runs_and_untrusted_access_is_rejected() {
        let run = Run::default();
        let recipe = run.result(crate::EXAMPLE).unwrap();
        assert_eq!(recipe.features.len(), 3);
        for source in [
            "import fs from 'node:fs'; export default fs",
            "export default { data: fetch('https://example.invalid') }",
            "export default new Date()",
            "export default Math.random()",
            "while (true) {}",
            "export default new ArrayBuffer(30000000)",
        ] {
            assert!(
                run.result(source).is_err(),
                "unexpected success for {source}"
            );
        }
    }
}
