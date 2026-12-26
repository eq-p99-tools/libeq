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
