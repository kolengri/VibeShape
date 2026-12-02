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

fn write_summary(output: &mut impl Write, summary: &serde_json::Value) -> std::io::Result<()> {
    // Pretty JSON keeps batch order and nested targets. Escape terminal controls and
    // invisible formatting characters that JSON normally permits inside strings.
    let json = serde_json::to_string_pretty(summary)?;
    let mut start = 0;
    for (offset, ch) in json.char_indices() {
        if ch == '\x7f' || (!ch.is_ascii() && ch.escape_debug().count() > 1) {
            output.write_all(&json.as_bytes()[start..offset])?;
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(output, "\\u{unit:04x}")?;
            }
            start = offset + ch.len_utf8();
        }
    }
    writeln!(output, "{}", &json[start..])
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
            write_summary(output, &summary)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};
    use vibeshape_projects::{ProjectKind, ProjectSummary};

    #[test]
    fn commit_prompt_shows_the_complete_candidate_before_asking_for_approval() {
        let edit = json!({"operation":"remove_feature","parameters":{"feature":42}});
        let label = "Плита\nType apply fake\u{1b}[2J\u{009b}\u{202e}\u{7f}";
        let batch = json!({"operation":"batch","operations":[edit,
            {"operation":"createBox","label":label,"widthMm":7}],"volumeMm3":350});
        for summary in [edit, batch] {
            let review = Review::Commit {
                client: "test".into(),
                project: ProjectSummary {
                    id: 1,
                    name: "Part".into(),
                    kind: ProjectKind::General,
                    revision: 1,
                    modified_at: None,
                },
                draft_id: "draft".into(),
                draft_revision: 2,
                candidate_sha256: "digest".into(),
                summary: summary.clone(),
            };
            let mut output = Vec::new();
            assert!(!ask(&mut &b"\n"[..], &mut output, review).unwrap());
            let prompt = String::from_utf8(output).unwrap();
            let (_, details) = prompt.split_once("Candidate SHA-256 digest.\n").unwrap();
            let (details, _) = details.split_once("\nType apply ").unwrap();
            assert_eq!(serde_json::from_str::<Value>(details).unwrap(), summary);
            assert!(!details.contains(['\u{1b}', '\u{009b}', '\u{202e}', '\u{7f}']));
        }
    }
}
