//! Borrowed records from an explicitly selected EQG `Water.dat` resource.
//!
//! A catalog can describe named water sheets and indexed surface materials.
//! This reader checks section framing and directive arity. Operands retain
//! their source spelling and offsets.

pub use crate::terrain_project::Token;
use crate::terrain_project::text_tokens;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    #[error("Water.dat byte limit {limit} exceeded by {len}")]
    ByteLimit { len: usize, limit: usize },
    #[error("empty Water.dat text at byte {offset}")]
    Empty { offset: usize },
    #[error("unexpected Water.dat directive at byte {offset}")]
    UnexpectedDirective { offset: usize },
    #[error("missing Water.dat value for directive at byte {offset}")]
    MissingValue { offset: usize },
    #[error("expected {expected} before end of Water.dat text at byte {offset}")]
    Unclosed {
        expected: &'static str,
        offset: usize,
    },
}

/// Section, record and property directives with their original operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecordKind<'a> {
    BeginSheets,
    EndSheets,
    BeginSheet(Token<'a>),
    EndSheet,
    BeginMaterials,
    EndMaterials,
    BeginMaterial,
    EndMaterial,
    MinX(Token<'a>),
    MaxX(Token<'a>),
    MinY(Token<'a>),
    MaxY(Token<'a>),
    ZHeight(Token<'a>),
    Index(Token<'a>),
    FresnelBias(Token<'a>),
    FresnelPower(Token<'a>),
    ReflectionAmount(Token<'a>),
    UvScale(Token<'a>),
    ReflectionColor([Token<'a>; 4]),
    WaterColor1([Token<'a>; 4]),
    WaterColor2([Token<'a>; 4]),
    NormalMap(Token<'a>),
    EnvironmentMap(Token<'a>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Record<'a> {
    pub key: Token<'a>,
    pub kind: RecordKind<'a>,
}

/// Immutable, structurally validated catalog that borrows the source bytes.
#[derive(Debug, Clone, Copy)]
pub struct WaterCatalog<'a> {
    source: &'a [u8],
    end: usize,
}

impl<'a> WaterCatalog<'a> {
    pub fn source(&self) -> &'a [u8] {
        self.source
    }

    pub fn nul_offset(&self) -> Option<usize> {
        (self.end < self.source.len()).then_some(self.end)
    }

    /// Opaque bytes following the first NUL, if present.
    pub fn trailing_data(&self) -> Option<&'a [u8]> {
        self.nul_offset().map(|offset| &self.source[offset + 1..])
    }

    /// Iterate all records in source order, including repeated sections and fields.
    pub fn records(&self) -> impl Iterator<Item = Record<'a>> + 'a + use<'a> {
        scan(&self.source[..self.end]).map(|record| record.expect("validated Water.dat text"))
    }
}

/// Read a Water.dat catalog with a 1 MiB input limit.
///
/// ```
/// use libeq_eqg::water_dat::{self, RecordKind};
/// let input = b"*BEGIN_WATERSHEETDATA *WATERSHEETDATA *INDEX 3 *ENDWATERSHEETDATA *END_WATERSHEETDATA";
/// let catalog = water_dat::parse(input)?;
/// let RecordKind::Index(id) = catalog.records().nth(2).unwrap().kind else {
///     unreachable!();
/// };
/// assert_eq!(id.bytes, b"3");
/// # Ok::<(), water_dat::ParseError>(())
/// ```
pub fn parse(input: &[u8]) -> Result<WaterCatalog<'_>, ParseError> {
    parse_with_limit(input, 1024 * 1024)
}

/// Read a catalog with a caller-supplied byte limit, including any opaque
/// suffix after the first NUL. Directives are case-sensitive. At least one
/// section is required. Either section type may occur in any order.
///
/// Parsing and each iteration take linear time and constant extra space.
/// Callers validate required fields, numeric values and unique IDs, resolve
/// resources and choose how to use the resulting geometry and materials.
pub fn parse_with_limit(input: &[u8], max_bytes: usize) -> Result<WaterCatalog<'_>, ParseError> {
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
    records.next().ok_or(ParseError::Empty { offset: end })??;
    for record in records {
        record?;
    }
    Ok(WaterCatalog { source: input, end })
}

#[derive(Clone, Copy)]
enum Scope {
    Document,
    Sheets,
    Sheet,
    Materials,
    Material,
}

impl Scope {
    fn expected_end(self) -> Option<&'static str> {
        match self {
            Self::Document => None,
            Self::Sheets => Some("*END_WATERSHEETS"),
            Self::Sheet => Some("*END_SHEET"),
            Self::Materials => Some("*END_WATERSHEETDATA"),
            Self::Material => Some("*ENDWATERSHEETDATA"),
        }
    }
}

fn scan(input: &[u8]) -> impl Iterator<Item = Result<Record<'_>, ParseError>> + '_ {
    let mut tokens = text_tokens(input);
    let mut scope = Scope::Document;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        let Some(key) = tokens.next() else {
            done = true;
            return scope.expected_end().map(|expected| {
                Err(ParseError::Unclosed {
                    expected,
                    offset: input.len(),
                })
            });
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
        (Document, b"*BEGIN_WATERSHEETS") => (BeginSheets, Sheets),
        (Sheets, b"*END_WATERSHEETS") => (EndSheets, Document),
        (Sheets, b"*WATERSHEET") => (BeginSheet(values::<1>(tokens, key)?[0]), Sheet),
        (Sheet, b"*END_SHEET") => (EndSheet, Sheets),
        (Document, b"*BEGIN_WATERSHEETDATA") => (BeginMaterials, Materials),
        (Materials, b"*END_WATERSHEETDATA") => (EndMaterials, Document),
        (Materials, b"*WATERSHEETDATA") => (BeginMaterial, Material),
        (Material, b"*ENDWATERSHEETDATA") => (EndMaterial, Materials),
        (Sheet, b"*MINX") => (MinX(values::<1>(tokens, key)?[0]), Sheet),
        (Sheet, b"*MAXX") => (MaxX(values::<1>(tokens, key)?[0]), Sheet),
        (Sheet, b"*MINY") => (MinY(values::<1>(tokens, key)?[0]), Sheet),
        (Sheet, b"*MAXY") => (MaxY(values::<1>(tokens, key)?[0]), Sheet),
        (Sheet, b"*ZHEIGHT") => (ZHeight(values::<1>(tokens, key)?[0]), Sheet),
        (Material, b"*INDEX") => (Index(values::<1>(tokens, key)?[0]), Material),
        (Sheet | Material, b"*FRESNELBIAS") => (FresnelBias(values::<1>(tokens, key)?[0]), *scope),
        (Sheet | Material, b"*FRESNELPOWER") => {
            (FresnelPower(values::<1>(tokens, key)?[0]), *scope)
        }
        (Sheet | Material, b"*REFLECTIONAMOUNT") => {
            (ReflectionAmount(values::<1>(tokens, key)?[0]), *scope)
        }
        (Sheet | Material, b"*UVSCALE") => (UvScale(values::<1>(tokens, key)?[0]), *scope),
        (Sheet | Material, b"*REFLECTIONCOLOR") => (ReflectionColor(values(tokens, key)?), *scope),
        (Sheet | Material, b"*WATERCOLOR1") => (WaterColor1(values(tokens, key)?), *scope),
        (Sheet | Material, b"*WATERCOLOR2") => (WaterColor2(values(tokens, key)?), *scope),
        (Sheet | Material, b"*NORMALMAP") => (NormalMap(values::<1>(tokens, key)?[0]), *scope),
        (Sheet | Material, b"*ENVIRONMENTMAP") => {
            (EnvironmentMap(values::<1>(tokens, key)?[0]), *scope)
        }
        _ => {
            return Err(ParseError::UnexpectedDirective {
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
