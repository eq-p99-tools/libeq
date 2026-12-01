//! Counted lists, as every fragment reads them.

use super::{WResult, WldDocError};
use nom::Parser;
use nom::error::{ErrorKind, ParseError};

/// The most items that take no bytes a list may hold.
///
/// A file can say a list holds any number of items. When each item takes
/// bytes, the input runs out and the read fails; when an item takes none (a
/// frame of no vertices, say), nothing stops the read, and a damaged count of
/// four thousand million costs memory for every one. No list a game file
/// holds comes near this many items of nothing.
const MAX_EMPTY_ITEMS: usize = u16::MAX as usize;

/// The most bytes a list sets aside before its first item is read, as nom's
/// own `count` limits it.
const MAX_INITIAL_CAPACITY_BYTES: usize = 65_536;

/// Reads `number` items one after another.
///
/// This is nom's `count` with one difference: a list of more than
/// [MAX_EMPTY_ITEMS] items that take no bytes is an error, where nom would
/// build them all out of nothing.
pub(crate) fn count<'a, O, F>(
    mut item: F,
    number: usize,
) -> impl FnMut(&'a [u8]) -> WResult<'a, Vec<O>>
where
    F: Parser<&'a [u8], Output = O, Error = WldDocError<'a>>,
{
    move |input: &'a [u8]| {
        let capacity = MAX_INITIAL_CAPACITY_BYTES / std::mem::size_of::<O>().max(1);
        let mut items = Vec::with_capacity(number.min(capacity));
        let mut rest = input;
        for _ in 0..number {
            match item.parse(rest) {
                Ok((next, value)) => {
                    if next.len() == rest.len() && number > MAX_EMPTY_ITEMS {
                        return Err(nom::Err::Failure(WldDocError::Parse {
                            input: rest,
                            message: format!("a list of {number} items that take no bytes"),
                        }));
                    }
                    items.push(value);
                    rest = next;
                }
                Err(nom::Err::Error(error)) => {
                    return Err(nom::Err::Error(WldDocError::append(
                        input,
                        ErrorKind::Count,
                        error,
                    )));
                }
                Err(error) => return Err(error),
            }
        }
        Ok((rest, items))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nom::number::complete::le_u8;

    #[test]
    fn it_reads_as_many_items_as_asked() {
        let (rest, items) = count(le_u8, 3).parse(&[1, 2, 3, 4]).unwrap();
        assert_eq!((rest, items), (&[4u8][..], vec![1, 2, 3]));
    }

    #[test]
    fn it_fails_where_the_input_runs_out_as_nom_does() {
        let ours = count(le_u8, 3).parse(&[1, 2]).unwrap_err();
        let noms = nom::multi::count(le_u8::<_, WldDocError<'_>>, 3)
            .parse(&[1, 2])
            .unwrap_err();
        assert_eq!(format!("{ours:?}"), format!("{noms:?}"));
    }

    #[test]
    fn it_reads_a_modest_list_of_items_that_take_no_bytes() {
        let (rest, frames) = count(count(le_u8, 0), 1000).parse(&[9]).unwrap();
        assert_eq!((rest, frames.len()), (&[9u8][..], 1000));
    }

    #[test]
    fn it_refuses_a_vast_list_of_items_that_take_no_bytes() {
        let error = count(count(le_u8, 0), u32::MAX as usize)
            .parse(&[9])
            .unwrap_err();
        let nom::Err::Failure(WldDocError::Parse { message, .. }) = error else {
            panic!("expected a parse failure, got {error:?}");
        };
        assert_eq!(message, "a list of 4294967295 items that take no bytes");
    }
}
