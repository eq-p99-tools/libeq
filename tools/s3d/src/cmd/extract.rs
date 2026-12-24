use std::error::Error;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::open_archive;

const HELP: &str = "\
s3d extract — Extract files from archive

Usage: s3d extract [options] <archive> [files...]

Extracts files from an archive. If no filenames are given,
all files are extracted.

Options:
  -o, --output <dir>     Output directory (created if needed)
  -v, --verbose          Print filenames as extracted
  -h, --help             Show this help

Aliases: x";

pub fn print_help() {
    println!("{}", HELP);
}

pub fn eprint_help() {
    eprintln!("{}", HELP);
}

/// Where a file of the archive goes. Its name comes from the archive, so one
/// that could lead out of the output folder is refused.
fn output_path(dir: Option<&str>, name: &str) -> Option<PathBuf> {
    let mut parts = Path::new(name).components();
    match (parts.next(), parts.next()) {
        (Some(Component::Normal(file)), None) => Some(Path::new(dir.unwrap_or("")).join(file)),
        _ => None,
    }
}

pub fn run(
    archive: &str,
    files: &[String],
    output: Option<&str>,
    verbose: bool,
) -> Result<(), Box<dyn Error>> {
    let (mut reader, all_filenames) = open_archive(archive)?;

    let to_extract: Vec<&str> = if files.is_empty() {
        all_filenames.iter().map(|s| s.as_str()).collect()
    } else {
        files.iter().map(|s| s.as_str()).collect()
    };

    if let Some(dir) = output {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {}", dir, e))?;
    }

    for name in &to_extract {
        let mut file_reader = reader
            .get_reader(name)
            .map_err(|e| format!("{}: {}: {}", archive, name, e))?
            .ok_or_else(|| format!("{}: {}: not found in archive", archive, name))?;

        let out_path = output_path(output, name)
            .ok_or_else(|| format!("{}: {}: not a plain file name", archive, name))?;

        let mut out_file =
            File::create(&out_path).map_err(|e| format!("{}: {}", out_path.display(), e))?;
        io::copy(&mut file_reader, &mut out_file)
            .map_err(|e| format!("{}: {}", out_path.display(), e))?;

        if verbose {
            println!("{}", name);
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use libeq_pfs::PfsWriter;

    #[test]
    fn it_never_writes_outside_the_output_folder() {
        let root = std::env::temp_dir().join(format!("s3d-extract-{}", std::process::id()));
        let output = root.join("output");
        fs::create_dir_all(&output).unwrap();
        let archive = root.join("test.s3d");
        let outside = root.join("outside.txt");
        for name in ["../outside.txt", outside.to_str().unwrap()] {
            let mut writer = PfsWriter::create(File::create(&archive).unwrap()).unwrap();
            writer.insert(name, &b"text"[..]).unwrap();
            writer.finish().unwrap();

            let result = run(archive.to_str().unwrap(), &[], output.to_str(), false);

            assert!(!outside.exists(), "{name}");
            assert!(result.is_err(), "{name}");
        }
        fs::remove_dir_all(&root).unwrap();
    }
}
