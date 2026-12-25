//! Borrowed text object-group records from explicitly selected TOG resources.
//!
//! This profile reads a case-sensitive `*BEGIN_OBJECTGROUP` block containing
//! object blocks. The reader keeps names, numbers and file operands as tokens
//! and leaves interpretation to the caller.

pub use crate::terrain_project::Token;
use crate::terrain_project::text_tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("TOG byte limit {limit} exceeded by {len}")]
    ByteLimit { len: usize, limit: usize },
    #[error("expected *BEGIN_OBJECTGROUP at byte {offset}")]
    MissingHeader { offset: usize },
    #[error("unexpected TOG token at byte {offset}")]
    UnexpectedToken { offset: usize },
    #[error("missing TOG value for directive at byte {offset}")]
    MissingValue { offset: usize },
    #[error("expected {expected} before end of TOG text at byte {offset}")]
    Unclosed {
        expected: &'static str,
        offset: usize,
    },
}

/// Group boundaries and object directives with their original operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind<'a> {
    BeginGroup,
    EndGroup,
    BeginObject,
    EndObject,
    Name(Token<'a>),
    Position([Token<'a>; 3]),
    Rotation([Token<'a>; 3]),
    Scale(Token<'a>),
    File([Token<'a>; 2]),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    pub key: Token<'a>,
    pub kind: RecordKind<'a>,
}

/// Immutable view of a structurally validated text object group.
#[derive(Debug, Clone, Copy)]
pub struct ObjectGroup<'a> {
    source: &'a [u8],
    end: usize,
}

impl<'a> ObjectGroup<'a> {
    pub fn source(&self) -> &'a [u8] {
        self.source
    }

    pub fn nul_offset(&self) -> Option<usize> {
        (self.end < self.source.len()).then_some(self.end)
    }

    /// Opaque source bytes following the first NUL, if present.
    pub fn trailing_data(&self) -> Option<&'a [u8]> {
        self.nul_offset().map(|offset| &self.source[offset + 1..])
    }

    /// Iterate records in source order, including repeated properties.
    pub fn records(&self) -> impl Iterator<Item = Record<'a>> + 'a + use<'a> {
        scan(&self.source[..self.end]).map(|record| record.expect("validated TOG text"))
    }
}

/// Read an explicitly selected TOG resource with a 1 MiB input limit.
pub fn parse(input: &[u8]) -> Result<ObjectGroup<'_>, ParseError> {
    parse_with_limit(input, 1024 * 1024)
}

/// The byte limit includes the preserved suffix. The first NUL ends the text.
/// Parsing and each record pass perform linear work without heap allocation.
pub fn parse_with_limit(input: &[u8], max_bytes: usize) -> Result<ObjectGroup<'_>, ParseError> {
    if input.len() > max_bytes {
        return Err(ParseError::ByteLimit {
            len: input.len(),
            limit: max_bytes,
        });
    }
    let end = input
        .iter()
        .position(|&byte| byte == 0)
        .unwrap_or(input.len());
    for record in scan(&input[..end]) {
        record?;
    }
    Ok(ObjectGroup { source: input, end })
}

#[derive(Clone, Copy)]
enum Scope {
    BeforeGroup,
    Group,
    Object,
    AfterGroup,
}

fn scan(input: &[u8]) -> impl Iterator<Item = Result<Record<'_>, ParseError>> + '_ {
    let mut tokens = text_tokens(input);
    let mut scope = Scope::BeforeGroup;
    let mut done = false;
    std::iter::from_fn(move || {
        use Scope::*;
        if done {
            return None;
        }
        let Some(key) = tokens.next() else {
            done = true;
            let expected = match scope {
                BeforeGroup => {
                    return Some(Err(ParseError::MissingHeader {
                        offset: input.len(),
                    }));
                }
                Group => "*END_OBJECTGROUP",
                Object => "*END_OBJECT",
                AfterGroup => return None,
            };
            return Some(Err(ParseError::Unclosed {
                expected,
                offset: input.len(),
            }));
        };
        let result = record(key, &mut scope, &mut tokens);
        done = result.is_err();
        Some(result)
    })
}

fn record<'a>(
    key: Token<'a>,
    scope: &mut Scope,
    tokens: &mut impl Iterator<Item = Token<'a>>,
) -> Result<Record<'a>, ParseError> {
    use RecordKind::*;
    use Scope::*;
    let (kind, next) = match (*scope, key.bytes) {
        (BeforeGroup, b"*BEGIN_OBJECTGROUP") => (BeginGroup, Group),
        (Group, b"*END_OBJECTGROUP") => (EndGroup, AfterGroup),
        (Group, b"*BEGIN_OBJECT") => (BeginObject, Object),
        (Object, b"*END_OBJECT") => (EndObject, Group),
        (Object, b"*NAME") => (Name(values::<1>(tokens, key)?[0]), Object),
        (Object, b"*POSITION") => (Position(values(tokens, key)?), Object),
        (Object, b"*ROTATION") => (Rotation(values(tokens, key)?), Object),
        (Object, b"*SCALE") => (Scale(values::<1>(tokens, key)?[0]), Object),
        (Object, b"*FILE") => (File(values(tokens, key)?), Object),
        (BeforeGroup, _) => {
            return Err(ParseError::MissingHeader {
                offset: key.byte_offset,
            });
        }
        _ => {
            return Err(ParseError::UnexpectedToken {
                offset: key.byte_offset,
            });
        }
    };
    *scope = next;
    Ok(Record { key, kind })
}

fn values<'a, const N: usize>(
    tokens: &mut impl Iterator<Item = Token<'a>>,
    key: Token<'a>,
) -> Result<[Token<'a>; N], ParseError> {
    let mut values = [key; N];
    for value in &mut values {
        *value = tokens
            .next()
            .filter(|token| !token.bytes.starts_with(b"*"))
            .ok_or(ParseError::MissingValue {
                offset: key.byte_offset,
            })?;
    }
    Ok(values)
}
