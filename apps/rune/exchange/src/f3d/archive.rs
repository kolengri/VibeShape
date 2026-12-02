// SPDX-License-Identifier: GPL-3.0-or-later
// Archive admission follows the VibeShape F3D reader and its Extrudo NOTICE.

use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};
use std::ops::Range;

use cadmpeg_asm::{asm_header, kernel_header::RefWidth};

use crate::ImportError;

const MIB: usize = 1024 * 1024;
const MAX_ENTRIES: usize = 4096;
const MAX_ENTRY: usize = 256 * MIB;
const MAX_TOTAL: usize = 512 * MIB;
const MAX_WINDOW: u64 = 32 * MIB as u64;
const MAX_RATIO: usize = 200;
const END_SIGNATURE: &[u8] = b"PK\x05\x06";

fn malformed(message: &'static str) -> ImportError {
    ImportError::InvalidSource(message)
}

fn read_u16(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes(bytes[at..at + 2].try_into().unwrap()).into()
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

struct Member<'a> {
    name: &'a str,
    local: usize,
    flags: usize,
    method: usize,
    compressed: usize,
    size: usize,
    crc: u32,
}

/// Validates the original archive and sends only bounded design and B-rep data
/// to the CAD decoder, using a fresh ZIP with ordinary stored members.
pub(super) fn normalized(bytes: &[u8]) -> Result<(Vec<u8>, bool), ImportError> {
    let (directory, members) = central_directory(bytes)?;
    let mut ranges = members
        .iter()
        .map(|member| local_payload(&bytes[..directory], member).map(|range| (member, range)))
        .collect::<Result<Vec<_>, _>>()?;
    ranges.sort_unstable_by_key(|(member, _)| member.local);

    let mut previous_end = 0;
    for (member, range) in &ranges {
        if member.local < previous_end {
            return Err(malformed("F3D ZIP members overlap."));
        }
        previous_end = occupied_end(&bytes[..directory], member, range.end)?;
    }

    let mut output = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let options =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut skipped_history = false;
    for (member, range) in ranges {
        if !needed(member.name) {
            continue;
        }
        output
            .start_file(member.name, options)
            .map_err(|_| malformed("Could not stage an F3D stream."))?;
        let payload = &bytes[range];
        if brep(member.name) {
            let mut decoded = Vec::new();
            decode_member(payload, &mut decoded, member)?;
            skipped_history |= strip_asm_history(&mut decoded)?;
            output.write_all(&decoded).map_err(ImportError::Stage)?;
        } else {
            decode_member(payload, &mut output, member)?;
        }
    }
    output
        .finish()
        .map(|writer| (writer.into_inner(), skipped_history))
        .map_err(|_| malformed("Could not finish staging the F3D archive."))
}

fn decode_member(
    payload: &[u8],
    output: &mut impl Write,
    member: &Member<'_>,
) -> Result<(), ImportError> {
    match member.method {
        0 => copy_member(payload, output, member),
        8 => {
            let mut decoder = flate2::bufread::DeflateDecoder::new(payload);
            copy_member(&mut decoder, output, member)?;
            if decoder.total_in() != payload.len() as u64 {
                return Err(malformed("The F3D DEFLATE member has trailing data."));
            }
            Ok(())
        }
        93 => {
            check_zstd_frame(payload, member.size)?;
            let decoder = ruzstd::decoding::StreamingDecoder::new(payload)
                .map_err(|_| malformed("Invalid F3D Zstandard stream."))?;
            copy_member(decoder, output, member)
        }
        _ => Err(malformed("Unsupported F3D ZIP compression method.")),
    }
}

fn strip_asm_history(bytes: &mut Vec<u8>) -> Result<bool, ImportError> {
    let Some(header) =
        asm_header::parse(bytes).filter(|header| header.metadata.has_history_partition())
    else {
        return Ok(false);
    };
    // The solved record slice carries the current geometry. Older snapshots
    // need the upstream history binder, whose clock is unavailable on wasm.
    let end = asm_header::solved_record_limit_with_header(bytes, &header)
        .ok_or_else(|| malformed("F3D has an invalid ASM history boundary."))?;
    let flag = match header.width {
        RefWidth::Four => 27,
        RefWidth::Eight => 39,
    };
    bytes[flag] &= !1;
    bytes.truncate(end);
    Ok(true)
}

fn occupied_end(
    bytes: &[u8],
    member: &Member<'_>,
    payload_end: usize,
) -> Result<usize, ImportError> {
    if member.flags & 8 == 0 {
        return Ok(payload_end);
    }
    let tail = &bytes[payload_end..];
    let descriptor = if tail.starts_with(b"PK\x07\x08") {
        4
    } else {
        0
    };
    let stored = tail
        .get(descriptor..descriptor + 12)
        .ok_or_else(|| malformed("Truncated F3D ZIP data descriptor."))?;
    if read_u32(stored, 0) != member.crc
        || read_u32(stored, 4) as usize != member.compressed
        || read_u32(stored, 8) as usize != member.size
    {
        return Err(malformed(
            "F3D ZIP data descriptor disagrees with its directory.",
        ));
    }
    Ok(payload_end + descriptor + 12)
}

fn needed(name: &str) -> bool {
    let base = name.rsplit('/').next().unwrap_or(name);
    matches!(base, "Manifest.dat" | "MetaStream.dat" | "BulkStream.dat") || brep(base)
}

fn brep(name: &str) -> bool {
    name.ends_with(".smb") || name.ends_with(".smbh")
}

fn central_directory(bytes: &[u8]) -> Result<(usize, Vec<Member<'_>>), ImportError> {
    let last = bytes
        .len()
        .checked_sub(22)
        .ok_or_else(|| malformed("F3D needs a ZIP end record."))?;
    let end = (last.saturating_sub(u16::MAX as usize)..=last)
        .rev()
        .find(|&at| &bytes[at..at + 4] == END_SIGNATURE)
        .ok_or_else(|| malformed("F3D needs a ZIP end record."))?;
    if end + 22 + read_u16(bytes, end + 20) != bytes.len() {
        return Err(malformed("Invalid F3D ZIP end record."));
    }
    let count = read_u16(bytes, end + 10);
    if read_u16(bytes, end + 4) != 0
        || read_u16(bytes, end + 6) != 0
        || count != read_u16(bytes, end + 8)
    {
        return Err(malformed("Split F3D ZIP archives are unsupported."));
    }
    if count > MAX_ENTRIES {
        return Err(ImportError::ComplexityLimit(
            "F3D ZIP exceeds 4,096 entries.",
        ));
    }
    let start = read_u32(bytes, end + 16) as usize;
    if start.checked_add(read_u32(bytes, end + 12) as usize) != Some(end) {
        return Err(malformed("Invalid F3D ZIP directory extent."));
    }
    let mut rest = &bytes[start..end];
    let mut entries = Vec::with_capacity(count);
    let mut names = BTreeSet::new();
    let mut expanded = 0usize;
    for _ in 0..count {
        if rest.len() < 46 || !rest.starts_with(b"PK\x01\x02") {
            return Err(malformed("Invalid F3D ZIP directory record."));
        }
        let name_end = 46 + read_u16(rest, 28);
        let next = name_end + read_u16(rest, 30) + read_u16(rest, 32);
        if next > rest.len() {
            return Err(malformed("Truncated F3D ZIP directory record."));
        }
        let name = std::str::from_utf8(&rest[46..name_end])
            .map_err(|_| malformed("F3D ZIP names must be UTF-8."))?;
        validate_name(name)?;
        if !names.insert(name) {
            return Err(malformed("Duplicate F3D ZIP member."));
        }
        let member = Member {
            name,
            flags: read_u16(rest, 8),
            method: read_u16(rest, 10),
            crc: read_u32(rest, 16),
            compressed: read_u32(rest, 20) as usize,
            size: read_u32(rest, 24) as usize,
            local: read_u32(rest, 42) as usize,
        };
        if read_u16(rest, 34) != 0 || member.flags & 0x2041 != 0 {
            return Err(malformed(
                "Encrypted or split F3D ZIP members are unsupported.",
            ));
        }
        if member.size > MAX_ENTRY {
            return Err(ImportError::ComplexityLimit(
                "An F3D ZIP entry exceeds 256 MiB expanded.",
            ));
        }
        expanded += member.size;
        if expanded > MAX_TOTAL {
            return Err(ImportError::ComplexityLimit(
                "F3D ZIP exceeds 512 MiB expanded.",
            ));
        }
        if member.size
            > member
                .compressed
                .saturating_mul(MAX_RATIO)
                .saturating_add(4096)
        {
            return Err(ImportError::ComplexityLimit(
                "An F3D ZIP entry exceeds the expansion ratio.",
            ));
        }
        entries.push(member);
        rest = &rest[next..];
    }
    if !rest.is_empty() {
        return Err(malformed(
            "F3D ZIP entry count disagrees with its directory.",
        ));
    }
    Ok((start, entries))
}

fn validate_name(name: &str) -> Result<(), ImportError> {
    let drive = name.as_bytes().get(1) == Some(&b':') && name.as_bytes()[0].is_ascii_alphabetic();
    if name.is_empty()
        || name.starts_with('/')
        || drive
        || name.chars().any(|c| c == '\\' || c.is_control())
        || name.split('/').any(|part| matches!(part, "." | ".."))
    {
        return Err(malformed("Unsafe F3D ZIP member name."));
    }
    Ok(())
}

fn local_payload(bytes: &[u8], member: &Member<'_>) -> Result<Range<usize>, ImportError> {
    let local = bytes
        .get(member.local..)
        .filter(|header| header.len() >= 30 && header.starts_with(b"PK\x03\x04"))
        .ok_or_else(|| malformed("Invalid F3D ZIP local header."))?;
    let name_end = 30 + read_u16(local, 26);
    let data_start = name_end + read_u16(local, 28);
    let data_end = data_start.checked_add(member.compressed);
    if read_u16(local, 6) != member.flags
        || read_u16(local, 8) != member.method
        || local.get(30..name_end) != Some(member.name.as_bytes())
        || member.flags & 8 == 0
            && (read_u32(local, 14) != member.crc
                || read_u32(local, 18) as usize != member.compressed
                || read_u32(local, 22) as usize != member.size)
    {
        return Err(malformed("F3D ZIP local and central headers disagree."));
    }
    let data_end = data_end
        .filter(|&end| end <= local.len())
        .ok_or_else(|| malformed("Invalid F3D ZIP member extent."))?;
    Ok(member.local + data_start..member.local + data_end)
}

fn copy_member(
    input: impl Read,
    output: &mut impl Write,
    member: &Member<'_>,
) -> Result<(), ImportError> {
    let mut input = input.take(member.size as u64 + 1);
    let mut bytes = [0; 8192];
    let mut written = 0;
    let mut crc = crc32fast::Hasher::new();
    loop {
        let count = input
            .read(&mut bytes)
            .map_err(|_| malformed("Could not decompress an F3D ZIP member."))?;
        if count == 0 {
            break;
        }
        written += count;
        if written > member.size {
            return Err(malformed("F3D ZIP member exceeds its declared size."));
        }
        crc.update(&bytes[..count]);
        output
            .write_all(&bytes[..count])
            .map_err(ImportError::Stage)?;
    }
    if written != member.size || crc.finalize() != member.crc {
        return Err(malformed(
            "F3D ZIP member size or checksum disagrees with its directory.",
        ));
    }
    Ok(())
}

fn check_zstd_frame(data: &[u8], size: usize) -> Result<(), ImportError> {
    const BAD_FRAME: &str = "F3D Zstandard requires one bounded frame without a dictionary.";
    let read = |at: usize, n: usize| {
        let mut bytes = [0; 8];
        bytes[..n].copy_from_slice(data.get(at..at + n).ok_or_else(|| malformed(BAD_FRAME))?);
        Ok::<u64, ImportError>(u64::from_le_bytes(bytes))
    };
    if read(0, 4)? != 0xfd2f_b528 {
        return Err(malformed(BAD_FRAME));
    }
    let flags = read(4, 1)?;
    if flags & 0x1b != 0 {
        return Err(malformed(BAD_FRAME));
    }
    let single_segment = flags & 0x20 != 0;
    let mut at = 5;
    let mut window = 0;
    if !single_segment {
        let descriptor = read(at, 1)?;
        let base = 1u64 << (10 + (descriptor >> 3));
        window = base + (base / 8) * (descriptor & 7);
        at += 1;
    }
    let content_bytes = match flags >> 6 {
        0 => usize::from(single_segment),
        descriptor => 1 << descriptor,
    };
    if content_bytes != 0 {
        let content_size = read(at, content_bytes)? + if content_bytes == 2 { 256 } else { 0 };
        if content_size != size as u64 {
            return Err(malformed(BAD_FRAME));
        }
        if single_segment {
            window = content_size;
        }
        at += content_bytes;
    }
    if window > MAX_WINDOW {
        return Err(ImportError::ComplexityLimit(
            "F3D Zstandard window exceeds 32 MiB.",
        ));
    }
    loop {
        let block = read(at, 3)? as usize;
        at += 3 + match (block >> 1) & 3 {
            0 | 2 => block >> 3,
            1 => 1,
            _ => return Err(malformed(BAD_FRAME)),
        };
        if block & 1 != 0 {
            break;
        }
    }
    if at + if flags & 4 == 0 { 0 } else { 4 } != data.len() {
        return Err(malformed(BAD_FRAME));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_only_framed_asm_history_and_clears_its_flag() {
        let mut bytes = b"ASM BinaryFile4".to_vec();
        bytes.extend([0; 12]);
        bytes.extend(1u32.to_le_bytes());
        for _ in 0..3 {
            bytes.extend([7, 1, b'X']);
        }
        for _ in 0..3 {
            bytes.push(6);
            bytes.extend(1f64.to_le_bytes());
        }
        bytes.extend(b"\x0d\x04body\x11");
        let boundary = bytes.len();
        bytes.extend(b"\x0d\x0bdelta_state\x11");
        assert!(strip_asm_history(&mut bytes).unwrap());
        assert_eq!(bytes.len(), boundary);
        assert_eq!(bytes[27], 0);
        assert!(bytes.ends_with(b"\x0d\x04body\x11"));
        assert!(!strip_asm_history(&mut bytes).unwrap());
        bytes[27] = 1;
        assert!(strip_asm_history(&mut bytes).is_err());
    }

    #[test]
    fn zstd_frame_requires_bounded_single_frame_and_exact_size() {
        const FRAME: &[u8] = &[0x28, 0xb5, 0x2f, 0xfd, 0x20, 3, 25, 0, 0, b'A', b'S', b'M'];
        check_zstd_frame(FRAME, 3).unwrap();
        let mut expanded = Vec::new();
        let member = Member {
            name: "test.smb",
            local: 0,
            flags: 0,
            method: 93,
            compressed: FRAME.len(),
            size: 3,
            crc: crc32fast::hash(b"ASM"),
        };
        copy_member(
            ruzstd::decoding::StreamingDecoder::new(FRAME).unwrap(),
            &mut expanded,
            &member,
        )
        .unwrap();
        assert_eq!(expanded, b"ASM");
        assert!(check_zstd_frame(FRAME, 4).is_err());
        assert!(check_zstd_frame(&FRAME[..FRAME.len() - 1], 3).is_err());
        assert!(check_zstd_frame(&[FRAME, FRAME].concat(), 3).is_err());
        let mut dictionary = FRAME.to_vec();
        dictionary[4] |= 1;
        assert!(check_zstd_frame(&dictionary, 3).is_err());
        let large_window = [0x28, 0xb5, 0x2f, 0xfd, 0, 0x80, 1, 0, 0];
        assert!(matches!(
            check_zstd_frame(&large_window, 0),
            Err(ImportError::ComplexityLimit(_))
        ));
    }
}
