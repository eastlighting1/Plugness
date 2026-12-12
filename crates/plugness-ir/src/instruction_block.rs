//! Static project-wide guidance and byte-preserving managed-block replacement.
//! IF-HOST-46/47/49-52. This module neither claims host enforcement nor writes files.
use plugness_types::Sha256;
use sha2::{Digest, Sha256 as Hasher};
use std::ops::Range;

pub const BEGIN: &str = "<!-- plugness:begin -->";
pub const END: &str = "<!-- plugness:end -->";

#[derive(Debug, Clone)]
pub struct Block {
    text: String,
    sha256: Sha256,
    lines: usize,
}
impl Block {
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Hash of the complete managed block, including markers and final LF.
    pub fn sha256(&self) -> &Sha256 {
        &self.sha256
    }
    pub fn lines(&self) -> usize {
        self.lines
    }
}

/// Only configuration identity enters generated text. Blueprint instructions,
/// session state and time cannot enter through this interface.
pub fn generate(snapshot: &Sha256) -> Block {
    let text = format!(
        "{BEGIN}\n\
         plugness-snapshot: sha256:{}\n\
         Plugness project guidance\n\
         Enforced controls: only controls implemented by the active host integration\n\
         and runtime are enforced. Consult the plan and reported enforcement levels;\n\
         this instruction text does not establish or raise an enforcement level.\n\
         Reading this file or configuration does not grant authority.\n\
         Advice: use plugness_read to inspect configuration and plugness_status\n\
         to inspect task state. Follow the applicable project and task instructions.\n\
         When plugness_report_done is available for your assigned task, use it to\n\
         report completion; a completion report does not itself accept the result.\n\
         If an action is denied, report its denial reason code. Do not work around\n\
         the denial or switch tools to evade the control.\n\
         {END}\n",
        snapshot.as_str()
    );
    Block {
        sha256: format!("{:x}", Hasher::digest(text.as_bytes()))
            .parse()
            .expect("SHA-256 produces lowercase hex"),
        lines: text.lines().count(),
        text,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    NestedBegin,
    OrphanEnd,
    MissingEnd,
    MultipleBlocks,
}

/// Locate exact marker lines in LF or CRLF text. Attribute-bearing, indented or
/// inline marker-like text is user content, not a managed marker. The returned
/// byte range includes the end marker's line ending when one exists.
pub fn locate(text: &str) -> Result<Option<Range<usize>>, Error> {
    let mut offset = 0;
    let mut begin = None;
    let mut block = None;
    for line in text.split_inclusive('\n') {
        let content = line
            .strip_suffix('\n')
            .map(|line| line.strip_suffix('\r').unwrap_or(line))
            .unwrap_or(line);
        if content == BEGIN {
            if begin.is_some() {
                return Err(Error::NestedBegin);
            }
            if block.is_some() {
                return Err(Error::MultipleBlocks);
            }
            begin = Some(offset);
        } else if content == END {
            let start = begin.take().ok_or(Error::OrphanEnd)?;
            block = Some(start..offset + line.len());
        }
        offset += line.len();
    }
    if begin.is_some() {
        return Err(Error::MissingEnd);
    }
    Ok(block)
}

#[derive(Debug)]
pub struct Update {
    pub content: String,
    pub changed: bool,
    pub managed_sha256: Sha256,
    pub block_lines: usize,
}

/// Compute an update without I/O. All existing bytes outside an existing block
/// are retained verbatim, including BOM, CRLF, Unicode and trailing spaces.
/// If no block exists, append it; add only the newline required to separate the
/// previous last line from the begin marker. Generated block bytes always use LF.
pub fn replace(existing: &str, block: &Block) -> Result<Update, Error> {
    let range = locate(existing)?;
    let mut content = String::with_capacity(existing.len() + block.text.len() + 1);
    match range {
        Some(range) => {
            content.push_str(&existing[..range.start]);
            content.push_str(&block.text);
            content.push_str(&existing[range.end..]);
        }
        None => {
            content.push_str(existing);
            if !existing.is_empty() && !existing.ends_with('\n') {
                content.push('\n');
            }
            content.push_str(&block.text);
        }
    }
    Ok(Update {
        changed: content != existing,
        content,
        managed_sha256: block.sha256.clone(),
        block_lines: block.lines,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block() -> Block {
        generate(&"a".repeat(64).parse().unwrap())
    }

    // verifies: RT-INS-02

    #[test]
    fn generated_guidance_is_static_bounded_and_has_one_snapshot_line() {
        let block = block();
        assert_eq!(
            block.text(),
            generate(&"a".repeat(64).parse().unwrap()).text()
        );
        assert_eq!(block.text().lines().next(), Some(BEGIN));
        assert_eq!(block.text().lines().last(), Some(END));
        assert_eq!(block.text().matches("plugness-snapshot:").count(), 1);
        assert!(
            block
                .text()
                .contains(&format!("plugness-snapshot: sha256:{}\n", "a".repeat(64)))
        );
        for required in [
            "Enforced controls:",
            "Advice:",
            "plugness_read",
            "plugness_report_done",
            "plugness_status",
            "denial reason code",
            "Do not work around",
            "Reading this file or configuration does not grant authority",
        ] {
            assert!(block.text().contains(required), "{required}");
        }
        assert!(block.lines() <= plugness_types::parameters::defaults::INSTRUCTION_MAX_LINES);
        assert!(
            block.text().len() as u64
                <= plugness_types::parameters::defaults::INSTRUCTION_MAX_KIB * 1024
        );
        assert_eq!(
            block.sha256().as_str(),
            format!("{:x}", Hasher::digest(block.text().as_bytes()))
        );
    }

    #[test]
    fn replacement_preserves_all_unmanaged_bytes_and_is_idempotent() {
        let prefix = "\u{feff}사용자 지침  \r\n\r\n";
        let suffix = "User tail\r\n\tkeep trailing spaces  ";
        let existing = format!("{prefix}{BEGIN}\r\nold\r\n{END}\r\n{suffix}");
        let update = replace(&existing, &block()).unwrap();
        assert_eq!(
            update.content,
            format!("{prefix}{}{suffix}", block().text())
        );
        assert!(update.changed);
        let again = replace(&update.content, &block()).unwrap();
        assert!(!again.changed);
        assert_eq!(again.content, update.content);
        assert_eq!(again.managed_sha256, update.managed_sha256);
        assert_eq!(again.block_lines, update.block_lines);
    }

    #[test]
    fn exact_markers_and_append_boundaries_are_respected() {
        let user = "<!-- plugness:begin snapshot=old -->\r\n <!-- plugness:end -->";
        assert_eq!(locate(user), Ok(None));
        for prefix in ["", "user", "user\n", "user\r\n", user] {
            let update = replace(prefix, &block()).unwrap();
            assert!(update.content.starts_with(prefix));
            let range = locate(&update.content).unwrap().unwrap();
            assert_eq!(&update.content[range], block().text());
            assert!(!replace(&update.content, &block()).unwrap().changed);
        }
        let eof = format!("{BEGIN}\nold\n{END}");
        assert_eq!(locate(&eof), Ok(Some(0..eof.len())));
        assert_eq!(replace(&eof, &block()).unwrap().content, block().text());
    }

    #[test]
    fn malformed_blocks_cannot_be_silently_overwritten() {
        for (text, error) in [
            (format!("{BEGIN}\nold"), Error::MissingEnd),
            (format!("{END}\n"), Error::OrphanEnd),
            (format!("{BEGIN}\n{BEGIN}\n{END}\n"), Error::NestedBegin),
            (
                format!("{BEGIN}\n{END}\n{BEGIN}\n{END}\n"),
                Error::MultipleBlocks,
            ),
            (format!("{BEGIN}\n{END}\n{END}\n"), Error::OrphanEnd),
        ] {
            let before = text.clone();
            assert_eq!(replace(&text, &block()).unwrap_err(), error);
            assert_eq!(text, before);
        }
    }
}
