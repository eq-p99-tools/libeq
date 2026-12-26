//! A copy of an archive holds the same files, whatever lies between them.

use std::io::Cursor;

use libeq_pfs::{PfsReader, PfsWriter};

type Bytes = Cursor<Vec<u8>>;

const FILES: [(&str, &[u8]); 4] = [
    ("a.txt", b"the first file"),
    ("b.txt", b"the second file, which is longer"),
    ("c.txt", b""),
    ("d.txt", &[0x64; 20_000]),
];

fn create(files: &[(&str, &[u8])]) -> PfsWriter<Bytes> {
    let mut writer = PfsWriter::create(Bytes::default()).unwrap();
    for (name, data) in files {
        writer.insert(*name, *data).unwrap();
    }
    writer
}

fn copy(archive: &[u8]) -> PfsWriter<Bytes> {
    let mut reader = PfsReader::open(Cursor::new(archive)).unwrap();
    reader.to_writer(Bytes::default()).unwrap()
}

fn finish(writer: PfsWriter<Bytes>) -> Vec<u8> {
    writer.finish().unwrap().into_inner()
}

fn assert_holds(archive: &[u8], files: &[(&str, &[u8])]) {
    let mut reader = PfsReader::open(Cursor::new(archive)).unwrap();
    assert_eq!(reader.filenames().unwrap().len(), files.len());
    for (name, data) in files {
        let read = reader.get(name).unwrap();
        assert_eq!(read.as_deref(), Some(*data), "{name}");
    }
}

#[test]
fn files_can_be_added_one_edit_at_a_time() {
    // Each edit leaves the directory it replaces between the files.
    let mut archive = finish(create(&FILES[..1]));
    for count in 2..=FILES.len() {
        let (name, data) = FILES[count - 1];
        let mut edit = copy(&archive);
        edit.insert(name, data).unwrap();
        archive = finish(edit);
        assert_holds(&archive, &FILES[..count]);
    }
}

#[test]
fn a_copy_leaves_out_the_data_of_a_removed_file() {
    let mut writer = create(&FILES);
    writer.remove("a.txt");
    let archive = finish(writer);
    let copied = finish(copy(&archive));

    assert!(copied.len() < archive.len());
    assert_holds(&copied, &FILES[1..]);
}

#[test]
fn a_copy_of_an_archive_without_gaps_is_the_same_file() {
    let archive = finish(create(&FILES));

    assert!(finish(copy(&archive)) == archive);
}

// Leave a name in the directory but either remove its index entry or
// give the entry a different name's CRC, as in some equipment archives.
fn unmatched_entry(keep: bool) -> Vec<u8> {
    let mut bytes = finish(create(&FILES[..1]));
    let word = |at| u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
    let index = word(0) as usize;
    assert_eq!(word(index), 2);
    let entry = if word(index + 4) == 0x6158_0ac9 {
        index + 16
    } else {
        index + 4
    };
    if keep {
        // The CRC of sample.dat, including the final zero.
        bytes[entry..entry + 4].copy_from_slice(&0xbef6_4eaau32.to_le_bytes());
    } else {
        bytes.drain(entry..entry + 12);
        bytes[index..index + 4].copy_from_slice(&1u32.to_le_bytes());
    }
    bytes
}

#[test]
fn copying_keeps_unlisted_data_and_does_not_assign_it_to_a_stray_name() {
    let original = unmatched_entry(true);
    let mut edit = copy(&original);
    assert_eq!(edit.filenames(), ["a.txt"]);
    edit.insert("new", &b"other"[..]).unwrap();
    for bytes in [finish(copy(&original)), finish(edit)] {
        let mut reader = PfsReader::open(Cursor::new(bytes)).unwrap();
        assert!(reader.filenames().unwrap().contains(&"a.txt".to_owned()));
        assert!(reader.get("a.txt").unwrap().is_none());
        assert_eq!(
            reader.get("sample.dat").unwrap().as_deref(),
            Some(FILES[0].1)
        );
    }
}

#[test]
fn a_directory_name_without_an_entry_can_be_removed_or_supplied() {
    let original = unmatched_entry(false);
    // The file data left behind by the removed index is just a gap.
    let copied = finish(copy(&original));
    let mut reader = PfsReader::open(Cursor::new(copied)).unwrap();
    assert_eq!(reader.filenames().unwrap(), ["a.txt"]);
    assert!(reader.get("a.txt").unwrap().is_none());
    assert_eq!(reader.archive_info().unwrap().file_count, 0);
    let mut edit = copy(&original);
    assert!(edit.remove("a.txt"));
    assert_holds(&finish(edit), &[]);
    let mut edit = copy(&original);
    edit.insert("a.txt", FILES[0].1).unwrap();
    assert_holds(&finish(edit), &FILES[..1]);
}

#[test]
fn an_unlisted_entry_still_needs_readable_blocks() {
    let mut original = unmatched_entry(true);
    // First block, following the 12 byte PFS header.
    original[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    let mut reader = PfsReader::open(Cursor::new(original)).unwrap();
    assert!(reader.to_writer(Bytes::default()).is_err());
}

#[test]
fn writing_an_unlisted_file_replaces_its_index_entry() {
    let mut edit = copy(&unmatched_entry(true));
    edit.insert("sample.dat", &b"new data"[..]).unwrap();
    let bytes = finish(edit);
    let index = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    // One member and the directory, even on disk before lookup by CRC.
    assert_eq!(&bytes[index..index + 4], &2u32.to_le_bytes());
    let mut reader = PfsReader::open(Cursor::new(bytes)).unwrap();
    assert!(reader.get("a.txt").unwrap().is_none());
    assert_eq!(reader.get("sample.dat").unwrap().unwrap(), b"new data");
}
