use std::{
    collections::HashSet,
    io::{BufWriter, Write},
    path::Path,
    sync::Arc,
};

use bxes::models::domain::{
    bxes_event_log::BxesEventLog, bxes_log_metadata::BxesGlobalKind, bxes_value::BxesValue,
};
use ficus::event_log::{
    bxes::{
        bxes_to_xes_converter::read_bxes_into_xes_log_from_bytes,
        xes_to_bxes_converter::write_event_log_to_bxes_bytes,
    },
    xes::writer::xes_event_log_writer::serialize_event_log,
};
use tempfile::NamedTempFile;

use super::{
    Error, decode_bxes,
    error::upstream,
    loader::{Format, format, read},
    xes,
};

/// Convert a UTF-8 XES document to a single-file bXES archive.
pub fn import_xes(bytes: &[u8]) -> Result<Vec<u8>, Error> {
    let log = xes::read(bytes)?;
    upstream("encode bXES with Ficus", || {
        write_event_log_to_bxes_bytes(&log, None)
    })
}

/// Convert a single-file bXES archive to XES, streaming repeated traces to the writer.
pub fn export_xes(bytes: &[u8], mut output: impl Write) -> Result<(), Error> {
    let native = decode_bxes(bytes)?;
    validate_export(&native.log)?;
    // Ficus exposes log metadata mapping only through its archive converter.
    // Keep the native decode for multiplicities and use Ficus for XES serialization.
    let converted = upstream("convert bXES with Ficus", || {
        read_bxes_into_xes_log_from_bytes(bytes)
    })?;
    let xml = upstream("serialize XES with Ficus", || {
        serialize_event_log(&converted.xes_log)
    })?;
    let document = roxmltree::Document::parse(&xml)
        .map_err(|error| Error::UnsupportedExport(format!("generated XES was invalid: {error}")))?;

    let root = document.root_element();
    let mut traces = root
        .children()
        .filter(|node| node.has_tag_name("trace"))
        .peekable();
    let variants = &native.log.variants;
    if traces.clone().count()
        != variants
            .iter()
            .filter(|variant| !variant.events.is_empty())
            .count()
    {
        return Err(Error::UnsupportedExport(
            "Ficus produced an unexpected number of traces".into(),
        ));
    }

    let close_log = xml
        .rfind("</log>")
        .ok_or_else(|| Error::UnsupportedExport("missing XES closing tag".into()))?;
    let header_end = traces.peek().map_or(close_log, |trace| trace.range().start);
    output
        .write_all(&xml.as_bytes()[..header_end])
        .map_err(Error::WriteOutput)?;

    for variant in variants {
        // The Ficus writer skips empty traces. Emit those here as well as
        // repeated copies of each serialized nonempty trace.
        let trace = if variant.events.is_empty() {
            "<trace/>"
        } else {
            let node = traces
                .next()
                .ok_or_else(|| Error::UnsupportedExport("missing serialized trace".into()))?;
            &xml[node.range()]
        };
        for _ in 0..variant.traces_count {
            output
                .write_all(trace.as_bytes())
                .map_err(Error::WriteOutput)?;
            output.write_all(b"\n").map_err(Error::WriteOutput)?;
        }
    }

    output
        .write_all(&xml.as_bytes()[close_log..])
        .map_err(Error::WriteOutput)?;
    Ok(())
}

fn validate_export(log: &BxesEventLog) -> Result<(), Error> {
    for classifier in log.metadata.classifiers.iter().flatten() {
        for key in &classifier.keys {
            if !matches!(key.as_ref(), BxesValue::String(key) if !key.is_empty() && !key.contains(|c: char| c.is_whitespace() || c == '\''))
            {
                return Err(Error::UnsupportedExport(
                    "classifier keys must be unquoted single words".into(),
                ));
            }
        }
    }

    let mut scopes = HashSet::new();
    for global in log.metadata.globals.iter().flatten() {
        if !scopes.insert(std::mem::discriminant(&global.entity_kind)) {
            return Err(Error::UnsupportedExport("duplicate global scope".into()));
        }
        validate_attributes(global.globals.iter(), false)?;
        if global.entity_kind == BxesGlobalKind::Event {
            for (key, value) in &global.globals {
                if matches!(key.as_ref(), BxesValue::String(key) if key.as_ref() == "concept:name")
                    && !matches!(value.as_ref(), BxesValue::String(_))
                    || matches!(key.as_ref(), BxesValue::String(key) if key.as_ref() == "time:timestamp")
                        && !matches!(value.as_ref(), BxesValue::Timestamp(_))
                {
                    return Err(Error::UnsupportedExport(format!(
                        "invalid event global: {key:?}"
                    )));
                }
            }
        }
    }
    validate_attributes(log.metadata.properties.iter().flatten(), false)?;
    for variant in &log.variants {
        if !variant.metadata.is_empty() {
            return Err(Error::UnsupportedExport(
                "trace variant metadata would be lost by the Ficus XES writer".into(),
            ));
        }
        for event in &variant.events {
            validate_attributes(event.attributes.iter().flatten(), true)?;
        }
    }
    Ok(())
}

fn validate_attributes<'a>(
    attributes: impl Iterator<Item = &'a (Arc<BxesValue>, Arc<BxesValue>)>,
    is_event: bool,
) -> Result<(), Error> {
    let mut keys = HashSet::new();
    for (key, value) in attributes {
        let BxesValue::String(key) = key.as_ref() else {
            return Err(Error::UnsupportedExport(
                "attribute key is not a string".into(),
            ));
        };
        if !keys.insert(key)
            || (is_event && matches!(key.as_ref(), "concept:name" | "time:timestamp"))
        {
            return Err(Error::UnsupportedExport(format!(
                "duplicate or reserved attribute key {key}"
            )));
        }
        let supported = match value.as_ref() {
            BxesValue::Float32(value) => value.is_finite(),
            BxesValue::Float64(value) => value.is_finite(),
            BxesValue::String(value) if key.as_ref() == "lifecycle:transition" => {
                xes::is_lifecycle(value)
            }
            BxesValue::Uint64(value) => i64::try_from(*value).is_ok(),
            BxesValue::Null
            | BxesValue::Artifact(_)
            | BxesValue::Drivers(_)
            | BxesValue::SoftwareEventType(_) => false,
            BxesValue::BrafLifecycle(_) | BxesValue::StandardLifecycle(_) => {
                key.as_ref() == "lifecycle:transition"
            }
            _ => true,
        };
        if !supported {
            return Err(Error::UnsupportedExport(format!(
                "unsupported value for attribute {key}: {value:?}"
            )));
        }
    }
    Ok(())
}

/// Convert by filename extension. The output must not already exist.
pub fn convert(input: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<(), Error> {
    let (input, output) = (input.as_ref(), output.as_ref());
    match (format(input)?, format(output)?) {
        (Format::Xes, Format::Bxes) => convert_xes_to_bxes(input, output),
        (Format::Bxes, Format::Xes) => convert_bxes_to_xes(input, output),
        _ => Err(Error::SameFormat),
    }
}

/// Import an XES file and publish the bXES archive without overwriting existing files.
pub fn convert_xes_to_bxes(input: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<(), Error> {
    let bytes = import_xes(&read(input.as_ref())?)?;
    write_new(output.as_ref(), |writer| {
        writer.write_all(&bytes).map_err(Error::WriteOutput)
    })
}

/// Export bXES to a new XES file without overwriting existing files.
pub fn convert_bxes_to_xes(input: impl AsRef<Path>, output: impl AsRef<Path>) -> Result<(), Error> {
    let bytes = read(input.as_ref())?;
    write_new(output.as_ref(), |writer| export_xes(&bytes, writer))
}

fn write_new(
    path: &Path,
    write: impl FnOnce(&mut BufWriter<&mut std::fs::File>) -> Result<(), Error>,
) -> Result<(), Error> {
    let file_error = |action, source| Error::File {
        action,
        path: path.to_owned(),
        source,
    };
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temporary =
        NamedTempFile::new_in(parent).map_err(|error| file_error("stage output for", error))?;
    let mut writer = BufWriter::new(temporary.as_file_mut());
    write(&mut writer).map_err(|error| match error {
        Error::WriteOutput(source) => file_error("write", source),
        other => other,
    })?;
    writer.flush().map_err(|error| file_error("flush", error))?;
    drop(writer);
    temporary
        .persist_noclobber(path)
        .map_err(|error| file_error("create output at", error.error))?;
    Ok(())
}
