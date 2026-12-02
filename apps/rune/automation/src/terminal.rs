use std::fs::{File, OpenOptions};
use std::io::{BufRead, BufReader, IsTerminal, Write};
use std::path::Path;
use std::sync::mpsc;

use tokio::sync::oneshot;
use uuid::Uuid;
use vibeshape_automation::Review;

struct Question {
    review: Review,
    reply: oneshot::Sender<Result<bool, String>>,
}

pub(crate) struct Terminal(mpsc::SyncSender<Question>);

impl Terminal {
    pub fn open(path: Option<&Path>) -> Result<Self, String> {
        let (input, output) = open_terminal(path)?;
        if !input.is_terminal() || !output.is_terminal() {
            return Err(
                "The review channel must be a terminal separate from MCP stdin and stdout.".into(),
            );
        }
        let (send, receive) = mpsc::sync_channel::<Question>(1);
        std::thread::Builder::new()
            .name("VibeShape host review".into())
            .spawn(move || {
                let mut input = BufReader::new(input);
                let mut output = output;
                for question in receive {
                    if question.reply.is_closed() {
                        continue;
                    }
                    let result = ask(&mut input, &mut output, question.review)
                        .map_err(|error| error.to_string());
                    let _ = question.reply.send(result);
                }
            })
            .map_err(|error| error.to_string())?;
        Ok(Self(send))
    }

    pub async fn review(&self, review: Review) -> Result<bool, String> {
        let (reply, result) = oneshot::channel();
        self.0
            .try_send(Question { review, reply })
            .map_err(|_| "A host review is already pending or unavailable.".to_owned())?;
        result
            .await
            .map_err(|_| "The host review terminal closed.".to_owned())?
    }
}

fn open_terminal(path: Option<&Path>) -> Result<(File, File), String> {
    let open = || -> std::io::Result<(File, File)> {
        if let Some(path) = path {
            let terminal = OpenOptions::new().read(true).write(true).open(path)?;
            return Ok((terminal.try_clone()?, terminal));
        }
        #[cfg(unix)]
        {
            let terminal = OpenOptions::new().read(true).write(true).open("/dev/tty")?;
            Ok((terminal.try_clone()?, terminal))
        }
        #[cfg(windows)]
        {
            Ok((
                File::open("CONIN$")?,
                OpenOptions::new().write(true).open("CONOUT$")?,
            ))
        }
    };
    open()
        .map_err(|error| format!("Open a local review terminal or configure --review-tty. {error}"))
}

fn clean(value: &str) -> String {
    // Do not allow metadata to generate control sequences or forge part of the approval prompt.
    value
        .chars()
        .take(120)
        .map(|character| {
            if character.is_ascii_graphic() || character == ' ' {
                character
            } else {
                '?'
            }
        })
        .collect()
}

fn ask(input: &mut impl BufRead, output: &mut impl Write, review: Review) -> std::io::Result<bool> {
    let verb = match review {
        Review::Pair { client, project } => {
            writeln!(
                output,
                "\nPair MCP client {} with project {} ({}, revision {})?",
                clean(&client),
                clean(&project.name),
                project.id,
                project.revision
            )?;
            "pair"
        }
        Review::Commit {
            client,
            project,
            draft_id,
            draft_revision,
            candidate_sha256,
            summary,
        } => {
            writeln!(
                output,
                "\nReview proposed CAD change from {} for project {} ({}, revision {}).",
                clean(&client),
                clean(&project.name),
                project.id,
                project.revision
            )?;
            writeln!(
                output,
                "Draft {draft_id}, revision {draft_revision}. Candidate SHA-256 {candidate_sha256}."
            )?;
            writeln!(
                output,
                "Box {}: {} × {} × {} mm. Resulting total volume {} mm³.",
                clean(summary["label"].as_str().unwrap_or("Box")),
                summary["widthMm"],
                summary["depthMm"],
                summary["heightMm"],
                summary["volumeMm3"]
            )?;
            "apply"
        }
        Review::Scope {
            client,
            project,
            expected,
            digest,
            summary,
            action,
            ..
        } => {
            writeln!(
                output,
                "\nReview requested by {} for project {} ({}, revision {}).",
                clean(&client),
                clean(&project.name),
                project.id,
                expected.head_revision
            )?;
            let label = action
                .review_text(|_| summary["target"]["name"].as_str().map(str::to_owned))
                .unwrap_or_default();
            let label: String = label
                .chars()
                .filter(|character| !character.is_control())
                .take(500)
                .collect();
            writeln!(output, "{label}")?;
            writeln!(output, "Scoped action SHA-256 {digest}.")?;
            "approve"
        }
    };
    let challenge = Uuid::new_v4().simple().to_string();
    let expected = format!("{verb} {}", &challenge[..8]);
    writeln!(
        output,
        "Type {expected} to approve, or press Enter to decline."
    )?;
    output.flush()?;
    let mut line = Vec::new();
    let mut bounded = std::io::Read::take(input.by_ref(), 128);
    bounded.read_until(b'\n', &mut line)?;
    Ok(line.ends_with(b"\n")
        && std::str::from_utf8(&line)
            .is_ok_and(|line| line.trim_end_matches(['\r', '\n']) == expected))
}
