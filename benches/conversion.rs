use std::{fmt::Write as _, fs, hint::black_box, time::Duration};

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use psilopogon::event_log::{convert, decode_bxes, export_xes, import_xes, load, load_bxes};
use tempfile::tempdir;

fn make_xes(events: usize) -> String {
    let mut xes = String::from("<log>\n");
    for trace in 0..events / 10 {
        xes.push_str("  <trace>\n");
        for event in 0..10 {
            let activity = (trace % 20 + event) % 20;
            writeln!(
                xes,
                "    <event><string key=\"concept:name\" value=\"activity-{activity}\"/><date key=\"time:timestamp\" value=\"2025-01-01T00:00:{event:02}Z\"/></event>"
            )
            .unwrap();
        }
        xes.push_str("  </trace>\n");
    }
    xes.push_str("</log>\n");
    xes
}

fn conversion(c: &mut Criterion) {
    let mut group = c.benchmark_group("event_log");
    for events in [1_000, 10_000, 100_000] {
        let dir = tempdir().unwrap();
        let xes_path = dir.path().join("input.xes");
        let bxes_path = dir.path().join("input.bxes");
        let xes_output = dir.path().join("output.xes");
        let bxes_output = dir.path().join("output.bxes");
        let xes = make_xes(events);
        let bxes = import_xes(xes.as_bytes()).unwrap();
        fs::write(&xes_path, &xes).unwrap();
        fs::write(&bxes_path, &bxes).unwrap();
        export_xes(&bxes, fs::File::create(&xes_output).unwrap()).unwrap();
        eprintln!(
            "{events} events: XES input {} bytes, bXES {} bytes, XES export {} bytes",
            xes.len(),
            bxes.len(),
            fs::metadata(&xes_output).unwrap().len()
        );

        group.bench_function(BenchmarkId::new("bytes_xes_to_bxes", events), |b| {
            b.iter(|| import_xes(black_box(xes.as_bytes())).unwrap())
        });
        group.bench_function(BenchmarkId::new("bytes_bxes_to_xes", events), |b| {
            b.iter(|| {
                let mut output = Vec::new();
                export_xes(black_box(&bxes), &mut output).unwrap();
                output
            })
        });
        group.bench_function(BenchmarkId::new("bytes_bxes_load", events), |b| {
            b.iter(|| decode_bxes(black_box(&bxes)).unwrap())
        });
        group.bench_function(BenchmarkId::new("bytes_xes_load", events), |b| {
            b.iter(|| decode_bxes(&import_xes(black_box(xes.as_bytes())).unwrap()).unwrap())
        });

        group.bench_function(BenchmarkId::new("file_xes_to_bxes", events), |b| {
            b.iter_batched(
                || {
                    if bxes_output.exists() {
                        fs::remove_file(&bxes_output).unwrap();
                    }
                },
                |()| convert(&xes_path, &bxes_output).unwrap(),
                criterion::BatchSize::PerIteration,
            )
        });
        group.bench_function(BenchmarkId::new("file_bxes_to_xes", events), |b| {
            b.iter_batched(
                || {
                    if xes_output.exists() {
                        fs::remove_file(&xes_output).unwrap();
                    }
                },
                |()| convert(&bxes_path, &xes_output).unwrap(),
                criterion::BatchSize::PerIteration,
            )
        });
        group.bench_function(BenchmarkId::new("file_bxes_load", events), |b| {
            b.iter(|| load_bxes(&bxes_path).unwrap())
        });
        group.bench_function(BenchmarkId::new("file_xes_load", events), |b| {
            b.iter(|| load(&xes_path).unwrap())
        });
    }
    group.finish();
}

criterion_group! {
    name = benches;
    config = Criterion::default()
        .sample_size(10)
        .warm_up_time(Duration::from_secs(1))
        .measurement_time(Duration::from_secs(3));
    targets = conversion
}
criterion_main!(benches);
