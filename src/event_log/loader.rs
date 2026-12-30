use std::{fs, path::Path};

use bxes::read::single_file_bxes_reader::read_bxes_from_archive_bytes;

use super::{Error, EventLog, error::upstream, import_xes};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Format {
    Bxes,
    Xes,
}

pub(super) fn format(path: &Path) -> Result<Format, Error> {
    match path.extension().and_then(|ext| ext.to_str()) {
        Some(ext) if ext.eq_ignore_ascii_case("bxes") => Ok(Format::Bxes),
        Some(ext) if ext.eq_ignore_ascii_case("xes") => Ok(Format::Xes),
        _ => Err(Error::UnsupportedFormat(path.to_owned())),
    }
}

pub(super) fn read(path: &Path) -> Result<Vec<u8>, Error> {
    fs::read(path).map_err(|source| Error::File {
        action: "read",
        path: path.to_owned(),
        source,
    })
}

/// Decode a single-file bXES archive to the native PM-IDE types.
pub fn decode_bxes(bytes: &[u8]) -> Result<EventLog, Error> {
    upstream("decode bXES", || read_bxes_from_archive_bytes(bytes))
}

/// Load a single-file bXES archive, preserving compressed trace variants.
pub fn load_bxes(path: impl AsRef<Path>) -> Result<EventLog, Error> {
    decode_bxes(&read(path.as_ref())?)
}

/// Detect the format from the extension and import XES through bXES.
pub fn load(path: impl AsRef<Path>) -> Result<EventLog, Error> {
    let path = path.as_ref();
    match format(path)? {
        Format::Bxes => load_bxes(path),
        Format::Xes => decode_bxes(&import_xes(&read(path)?)?),
    }
}
