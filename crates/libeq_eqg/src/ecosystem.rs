//! Borrowed EQG ecosystem records with explicit texture, object and flora scope.
//!
//! Call this reader after selecting an ECO resource. The text has no separate
//! magic or binary version field. Values remain source tokens for the caller.

pub use crate::terrain_project::Token;
use crate::terrain_project::text_tokens;

const DEFAULT_MAX_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("ecosystem byte limit {limit} exceeded by {len}")]
    ByteLimit { len: usize, limit: usize },
    #[error("empty ecosystem text")]
    Empty,
    #[error("unexpected ecosystem directive at byte {offset}")]
    UnexpectedDirective { offset: usize },
    #[error("missing ecosystem value for directive at byte {offset}")]
    MissingValue { offset: usize },
    #[error("expected {expected} before end of ecosystem text at byte {offset}")]
    Unclosed {
        expected: &'static str,
        offset: usize,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Texture,
    Object,
    Flora,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind {
    BeginPart(Part),
    EndPart(Part),
    BeginLayer,
    EndLayer,
    BeginChildLayer,
    EndChildLayer,
    Property,
}

/// One directive and its raw value when the supported grammar supplies one.
/// Begin-layer records carry the layer name as their value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    pub kind: RecordKind,
    pub key: Token<'a>,
    pub value: Option<Token<'a>>,
}

/// An immutable, structurally validated source view.
#[derive(Debug, Clone, Copy)]
pub struct Ecosystem<'a> {
    source: &'a [u8],
    end: usize,
}

impl<'a> Ecosystem<'a> {
    pub fn source(&self) -> &'a [u8] {
        self.source
    }

    pub fn nul_offset(&self) -> Option<usize> {
        (self.end < self.source.len()).then_some(self.end)
    }

    /// Opaque source bytes after the first NUL, when present.
    pub fn trailing_data(&self) -> Option<&'a [u8]> {
        self.nul_offset().map(|offset| &self.source[offset + 1..])
    }

    /// Iterate structurally validated records in source order. Repeated keys
    /// and parts are retained. The iterator borrows the original input.
    pub fn records(&self) -> impl Iterator<Item = Record<'a>> + 'a + use<'a> {
        scan(&self.source[..self.end]).map(|record| record.expect("validated ecosystem text"))
    }
}

/// Read an explicitly selected ECO resource with a 1 MiB input limit.
///
/// This profile accepts the case-sensitive texture, object and flora blocks
/// and their scoped layer directives. Texture layers can contain child
/// layers. Numeric spelling and resource names are preserved for consumers.
/// See [parse_with_limit] for framing and work bounds.
///
/// ```
/// use libeq_eqg::ecosystem::{self, Part, RecordKind};
/// let doc = ecosystem::parse(b"*TEXTUREPART *LAYER soil *COVERMAP soil.dds *END_LAYER *END_TEXTUREPART")?;
/// let mut records = doc.records();
/// assert_eq!(records.next().unwrap().kind, RecordKind::BeginPart(Part::Texture));
/// assert_eq!(records.nth(1).unwrap().value.unwrap().bytes, b"soil.dds");
/// # Ok::<(), ecosystem::ParseError>(())
/// ```
pub fn parse(input: &[u8]) -> Result<Ecosystem<'_>, ParseError> {
    parse_with_limit(input, DEFAULT_MAX_BYTES)
}

/// Read an ECO source within a caller-supplied byte limit.
///
/// The limit counts the complete input, including any opaque suffix. The
/// first NUL ends the records. The text uses the same whitespace and
/// trailing-byte treatment as [crate::terrain_project::Project::tokens].
/// A scan checks nesting and directive arity before returning a view.
/// Parsing and each record pass perform linear work without heap allocation.
/// Callers own archive lookup, value validation and rendering policy.
pub fn parse_with_limit(input: &[u8], max_bytes: usize) -> Result<Ecosystem<'_>, ParseError> {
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
    let mut records = scan(&input[..end]);
    records.next().ok_or(ParseError::Empty)??;
    for record in records {
        record?;
    }
    Ok(Ecosystem { source: input, end })
}

#[derive(Clone, Copy)]
enum Block {
    Document,
    Section(Part),
    Layer(Part),
    ChildLayer,
}

impl Block {
    fn expected_end(self) -> Option<&'static str> {
        match self {
            Self::Document => None,
            Self::Section(Part::Texture) => Some("*END_TEXTUREPART"),
            Self::Section(Part::Object) => Some("*END_OBJECTPART"),
            Self::Section(Part::Flora) => Some("*END_FLORAPART"),
            Self::Layer(_) => Some("*END_LAYER"),
            Self::ChildLayer => Some("*END_CHILDLAYER"),
        }
    }
}

fn scan(input: &[u8]) -> impl Iterator<Item = Result<Record<'_>, ParseError>> + '_ {
    let mut tokens = text_tokens(input);
    let mut block = Block::Document;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let Some(key) = tokens.next() else {
            done = true;
            return block.expected_end().map(|expected| {
                Err(ParseError::Unclosed {
                    expected,
                    offset: input.len(),
                })
            });
        };
        let result = record(key, &mut block, &mut tokens);
        done = result.is_err();
        Some(result)
    })
}

fn record<'a>(
    key: Token<'a>,
    block: &mut Block,
    tokens: &mut impl Iterator<Item = Token<'a>>,
) -> Result<Record<'a>, ParseError> {
    use Block::*;
    use RecordKind::*;
    let (kind, next) = match (*block, key.bytes) {
        (Document, b"*TEXTUREPART") => (BeginPart(Part::Texture), Section(Part::Texture)),
        (Document, b"*OBJECTPART") => (BeginPart(Part::Object), Section(Part::Object)),
        (Document, b"*FLORAPART") => (BeginPart(Part::Flora), Section(Part::Flora)),
        (Section(part), end)
            if block
                .expected_end()
                .is_some_and(|key| end == key.as_bytes()) =>
        {
            (EndPart(part), Document)
        }
        (Section(part), b"*LAYER") => (BeginLayer, Layer(part)),
        (Layer(part), b"*END_LAYER") => (EndLayer, Section(part)),
        (Layer(Part::Texture), b"*CHILDLAYER") => (BeginChildLayer, ChildLayer),
        (ChildLayer, b"*END_CHILDLAYER") => (EndChildLayer, Layer(Part::Texture)),
        (Layer(part), field) if is_property(part, field) => (Property, *block),
        (ChildLayer, field) if is_property(Part::Texture, field) => (Property, ChildLayer),
        _ => {
            return Err(ParseError::UnexpectedDirective {
                offset: key.byte_offset,
            });
        }
    };
    let value = if matches!(kind, BeginLayer | BeginChildLayer | Property) {
        Some(tokens.next().ok_or(ParseError::MissingValue {
            offset: key.byte_offset,
        })?)
    } else {
        None
    };
    *block = next;
    Ok(Record { kind, key, value })
}

fn is_property(part: Part, key: &[u8]) -> bool {
    if matches!(
        key,
        b"*MINHEIGHT" | b"*MAXHEIGHT" | b"*HEIGHTTOL" | b"*MINSLOPE" | b"*MAXSLOPE" | b"*SLOPETOL"
    ) {
        return true;
    }
    match part {
        Part::Texture => matches!(
            key,
            b"*COVERMAP"
                | b"*BLENDMAP"
                | b"*BLENDSOFTNESS"
                | b"*LAYERINGMAP"
                | b"*LAYERINGAREA"
                | b"*DETAILMAP"
                | b"*NORMALMAP"
                | b"*DETAILREPEAT"
                | b"*NORMALREPEAT"
        ),
        Part::Object | Part::Flora => {
            matches!(
                key,
                b"*TEXTURELAYER" | b"*DENSITY" | b"*ITERATIONS" | b"*MINSCALE" | b"*MAXSCALE"
            ) || matches!(
                (part, key),
                (Part::Object, b"*OBJECT") | (Part::Flora, b"*FLORA" | b"*MINALPHA")
            )
        }
    }
}
