use std::{fs, path::Path, process::Command, sync::Arc};

use bxes::{
    models::{
        domain::{
            bxes_event_log::{BxesEvent, BxesEventLog, BxesTraceVariant},
            bxes_lifecycle::StandardLifecycle,
            bxes_log_metadata::{BxesEventLogMetadata, BxesGlobalKind},
            bxes_value::BxesValue,
        },
        system_models::SystemMetadata,
    },
    writer::{single_file_bxes_writer::write_bxes_to_bytes, writer_utils::BxesLogWriteData},
};
use psilopogon::event_log::{
    Error, Statistics, convert, decode_bxes, export_xes, import_xes, load, load_bxes, statistics,
};

const TYPED: &[u8] = include_bytes!("fixtures/typed.xes");
const FIRST: &str = "Проверка & обзор";

fn string(value: &str) -> Arc<BxesValue> {
    Arc::new(BxesValue::String(value.into()))
}

fn names(log: &BxesEventLog) -> Vec<Vec<&str>> {
    log.variants
        .iter()
        .map(|variant| {
            variant
                .events
                .iter()
                .map(|event| match event.name.as_ref() {
                    BxesValue::String(value) => value.as_ref(),
                    value => panic!("expected event name, got {value:?}"),
                })
                .collect()
        })
        .collect()
}

fn typed_expected() -> Statistics {
    Statistics {
        traces: 4,
        events: 6,
        unique_activities: 2,
        unique_variants: 3,
    }
}

#[test]
fn xes_round_trip_preserves_supported_data() {
    let dir = tempfile::tempdir().unwrap();
    let xes = dir.path().join("input.XES");
    let bxes = dir.path().join("converted.bxes");
    let exported = dir.path().join("exported.xes");
    fs::write(&xes, TYPED).unwrap();

    let first = load(&xes).unwrap().log;
    assert_eq!(
        names(&first),
        [
            vec![FIRST, "Finish"],
            vec![],
            vec![FIRST, "Finish"],
            vec!["Finish", FIRST]
        ]
    );
    assert_eq!(statistics(&first).unwrap(), typed_expected());
    let first_event = &first.variants[0].events[0];
    assert_eq!(first_event.timestamp, 123_456_789);
    assert_eq!(first.variants[0].events[1].timestamp, 2_000_000_000);
    let attrs = first_event.attributes.as_ref().unwrap();
    for (key, value) in [
        ("items", BxesValue::Int64(-42)),
        ("cost", BxesValue::Float64(3.25)),
        (
            "record",
            BxesValue::Guid(uuid::Uuid::from_u128(
                0x00112233_4455_6677_8899_aabbccddeeff,
            )),
        ),
        ("started", BxesValue::Timestamp(-1_000_000_000)),
        (
            "lifecycle:transition",
            BxesValue::StandardLifecycle(StandardLifecycle::Complete),
        ),
        ("note", BxesValue::String("<ready> \"yes\"".into())),
    ] {
        assert!(attrs.contains(&(string(key), Arc::new(value))), "{key}");
    }
    assert_eq!(attrs.len(), 6);
    assert_eq!(
        first.variants[0].events[1].attributes.as_ref().unwrap(),
        &[(string("approved"), Arc::new(BxesValue::Bool(false)))]
    );
    let globals = first.metadata.globals.as_ref().unwrap();
    assert_eq!(globals.len(), 2);
    assert!(
        globals
            .iter()
            .any(|global| global.entity_kind == BxesGlobalKind::Trace
                && global.globals == [(string("region"), string("North"))])
    );
    assert!(globals.iter().any(|global| {
        global.entity_kind == BxesGlobalKind::Event
            && global
                .globals
                .contains(&(string("approved"), Arc::new(BxesValue::Bool(true))))
    }));
    assert_eq!(
        first.metadata.extensions.as_ref().unwrap()[0].name,
        string("Concept & identity")
    );
    assert_eq!(
        first.metadata.classifiers.as_ref().unwrap()[0].keys,
        [string("concept:name"), string("lifecycle:transition")]
    );
    assert_eq!(
        first.metadata.properties.as_ref().unwrap(),
        &[(string("concept:name"), string("Synthetic log"))]
    );

    convert(&xes, &bxes).unwrap();
    assert_eq!(
        statistics(&load_bxes(&bxes).unwrap().log).unwrap(),
        typed_expected()
    );
    convert(&bxes, &exported).unwrap();
    let final_log = load(exported).unwrap().log;
    assert_eq!(names(&final_log), names(&first));
    assert_eq!(final_log.variants, first.variants);
    assert_eq!(final_log.metadata, first.metadata);
    assert_eq!(statistics(&final_log).unwrap(), typed_expected());
}

// Build an independent, upstream-compatible archive directly with the native writer.
fn native_fixture(with_metadata: bool) -> Vec<u8> {
    let event = |name| BxesEvent {
        name: string(name),
        timestamp: 0,
        attributes: None,
    };
    let variants = vec![
        BxesTraceVariant {
            traces_count: 3,
            metadata: if with_metadata {
                vec![(string("case:group"), string("sample"))]
            } else {
                vec![]
            },
            events: vec![event("A"), event("B")],
        },
        BxesTraceVariant {
            traces_count: 2,
            metadata: vec![],
            events: vec![],
        },
        BxesTraceVariant {
            traces_count: 1,
            metadata: vec![],
            events: vec![event("B")],
        },
        BxesTraceVariant {
            traces_count: 0,
            metadata: vec![],
            events: vec![event("Ignored")],
        },
    ];
    write_bxes_to_bytes(&BxesLogWriteData {
        log: BxesEventLog {
            version: 1,
            metadata: BxesEventLogMetadata {
                extensions: None,
                classifiers: None,
                properties: None,
                globals: None,
            },
            variants,
        },
        system_metadata: SystemMetadata::new(None),
    })
    .unwrap()
}

#[test]
fn native_multiplicities_and_boundaries_survive_xes_export() {
    let bytes = native_fixture(false);
    let native = decode_bxes(&bytes).unwrap();
    assert_eq!(
        native
            .log
            .variants
            .iter()
            .map(|v| v.traces_count)
            .collect::<Vec<_>>(),
        [3, 2, 1, 0]
    );
    let expected = Statistics {
        traces: 6,
        events: 7,
        unique_activities: 2,
        unique_variants: 3,
    };
    assert_eq!(statistics(&native.log).unwrap(), expected);

    let mut xes = Vec::new();
    export_xes(&bytes, &mut xes).unwrap();
    let round_trip = decode_bxes(&import_xes(&xes).unwrap()).unwrap();
    assert_eq!(
        names(&round_trip.log),
        [
            vec!["A", "B"],
            vec!["A", "B"],
            vec!["A", "B"],
            vec![],
            vec![],
            vec!["B"]
        ]
    );
    assert_eq!(statistics(&round_trip.log).unwrap(), expected);
}

#[test]
fn native_trace_metadata_survives_loading_and_blocks_lossy_export() {
    let bytes = native_fixture(true);
    let native = decode_bxes(&bytes).unwrap();
    assert_eq!(
        native.log.variants[0].metadata,
        [(string("case:group"), string("sample"))]
    );

    let mut output = Vec::new();
    assert!(
        matches!(export_xes(&bytes, &mut output), Err(Error::UnsupportedExport(message)) if message.contains("variant metadata"))
    );
    assert!(output.is_empty());
}

#[test]
fn empty_logs_and_empty_traces_load() {
    for (xml, count) in [
        (b"<log/>".as_slice(), 0),
        (b"<log><trace/></log>".as_slice(), 1),
    ] {
        let bytes = import_xes(xml).unwrap();
        let log = decode_bxes(&bytes).unwrap().log;
        assert_eq!(log.variants.len(), count);
        let mut output = Vec::new();
        export_xes(&bytes, &mut output).unwrap();
        assert_eq!(
            decode_bxes(&import_xes(&output).unwrap())
                .unwrap()
                .log
                .variants
                .len(),
            count
        );
    }
}

#[test]
fn invalid_inputs_return_errors() {
    for malformed in [
        "<log><trace>",
        "<anything/>",
        "<log><trace><event/></trace></log>",
        "<log><trace><string key=\"concept:name\" value=\"case1\"/></trace></log>",
        "<log><int key=\"count\" value=\"wrong\"/></log>",
        "<log><list key=\"nested\"/></log>",
        "<log><date key=\"outside-range\" value=\"1500-01-01T00:00:00Z\"/></log>",
        "<log><string key=\"lifecycle:transition\" value=\"custom\"/></log>",
        "<x:log xmlns:x=\"urn:test\"/>",
    ] {
        assert!(
            matches!(import_xes(malformed.as_bytes()), Err(Error::Xes(_))),
            "{malformed}"
        );
    }
    assert!(decode_bxes(b"not an archive").is_err());
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        load(dir.path().join("missing.bxes")),
        Err(Error::File { .. })
    ));
    assert!(matches!(
        load(dir.path().join("input.txt")),
        Err(Error::UnsupportedFormat(_))
    ));
}

fn cli(command: &str, paths: &[&Path]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_psilopogon"))
        .arg(command)
        .args(paths)
        .output()
        .unwrap()
}

#[test]
fn cli_reports_stats_and_never_overwrites_or_publishes_failed_output() {
    let dir = tempfile::tempdir().unwrap();
    let xes = dir.path().join("input.xes");
    let bxes = dir.path().join("log.bxes");
    let exported = dir.path().join("output.xes");
    fs::write(&xes, TYPED).unwrap();
    assert!(cli("convert", &[&xes, &bxes]).status.success());
    assert!(cli("convert", &[&bxes, &exported]).status.success());
    for path in [&xes, &bxes, &exported] {
        let info = cli("info", &[path]);
        assert!(info.status.success());
        assert_eq!(
            String::from_utf8(info.stdout).unwrap(),
            "Traces: 4\nEvents: 6\nUnique activities: 2\nUnique variants: 3\n"
        );
    }
    let before = fs::read(&bxes).unwrap();
    let conflict = cli("convert", &[&xes, &bxes]);
    assert!(!conflict.status.success());
    assert!(String::from_utf8_lossy(&conflict.stderr).contains("create output"));
    assert_eq!(fs::read(&bxes).unwrap(), before);

    let bad_xes = dir.path().join("bad.xes");
    let absent_bxes = dir.path().join("absent.bxes");
    fs::write(&bad_xes, "<log><trace>").unwrap();
    assert!(!cli("convert", &[&bad_xes, &absent_bxes]).status.success());
    assert!(!absent_bxes.exists());
    assert!(!cli("info", &[&absent_bxes]).status.success());
    let native = dir.path().join("metadata.bxes");
    fs::write(&native, native_fixture(true)).unwrap();
    let absent_xes = dir.path().join("absent.xes");
    assert!(!cli("convert", &[&native, &absent_xes]).status.success());
    assert!(!absent_xes.exists());
}
