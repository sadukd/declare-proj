use std::{
    fmt::Display,
    io,
    panic::{AssertUnwindSafe, catch_unwind},
    path::PathBuf,
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported format for {0}; expected .xes or .bxes")]
    UnsupportedFormat(PathBuf),
    #[error("conversion requires one .xes path and one .bxes path")]
    SameFormat,
    #[error("cannot {action} {path}: {source}")]
    File {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("invalid or unsupported XES: {0}")]
    Xes(String),
    #[error("bXES cannot be exported to XES: {0}")]
    UnsupportedExport(String),
    #[error("{0}: {1}")]
    Upstream(&'static str, String),
    #[error("cannot write conversion output: {0}")]
    WriteOutput(#[source] io::Error),
    #[error("event log statistics exceed the supported count range")]
    CountOverflow,
}

pub(super) fn upstream<T, E: Display>(
    operation: &'static str,
    run: impl FnOnce() -> Result<T, E>,
) -> Result<T, Error> {
    // The pinned reader has unchecked table lookups on malformed input.
    catch_unwind(AssertUnwindSafe(run))
        .map_err(|panic| {
            let message = panic
                .downcast_ref::<String>()
                .map(String::as_str)
                .or_else(|| panic.downcast_ref::<&str>().copied())
                .unwrap_or("upstream panicked");
            Error::Upstream(operation, message.to_owned())
        })?
        .map_err(|error| Error::Upstream(operation, error.to_string()))
}
