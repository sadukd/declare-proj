# Initial event-log benchmarks

Ran Criterion 0.8.2 with Cargo's optimized bench profile using Rust 1.101.0 (`4fe83d837`) on an Intel Core Ultra 5 225H (14 logical CPUs), Ubuntu 24.04.4 LTS x86-64 under WSL2 (kernel `6.18.58.1-microsoft-standard-WSL2`). The workspace and temporary directory were on ext4. Ficus and bXES use PM-IDE commit `4cc4d5c32aa68797fdc6314bd220afdf8fc89c67`.

```sh
cargo bench --locked --bench conversion -- --noplot
```

The benchmark generates deterministic XES logs with 100, 1,000 or 10,000 traces and 10 events per trace. Activity names cycle across 20 activities using `(trace_index % 20 + event_index) % 20`. Timestamps use seconds 00–09 on 2025-01-01 UTC. The benchmark imports each dataset to create the corresponding bXES archive. Each archive stores one native variant per input trace.

Each operation uses a one-second warmup, a three-second target measurement window and ten samples. Results report the Criterion median estimate in milliseconds per operation. File measurements include path I/O and, for conversion, creation and publication of a new output file. Deleting prior outputs runs outside the timing interval. Filesystem caches were left enabled. Byte measurements start from buffers and convert to buffers where needed. PM-IDE still uses temporary files internally for archive extraction and creation. XES loading includes both import and native decoding.

## File sizes

| Events | Traces | XES input (bytes) | bXES archive (bytes) | XES export (bytes) |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 100 | 126,613 | 750 | 150,414 |
| 10,000 | 1,000 | 1,266,013 | 1,403 | 1,504,014 |
| 100,000 | 10,000 | 12,660,013 | 7,262 | 15,040,014 |

## Buffer API timings

| Operation | 1,000 events | 10,000 events | 100,000 events |
| --- | ---: | ---: | ---: |
| Convert XES to bXES | 2.951 ms | 25.702 ms | 249.664 ms |
| Convert bXES to XES | 1.507 ms | 14.659 ms | 155.104 ms |
| Load bXES | 0.164 ms | 0.725 ms | 5.677 ms |
| Load XES through bXES | 3.077 ms | 25.439 ms | 260.229 ms |

## File API timings

| Operation | 1,000 events | 10,000 events | 100,000 events |
| --- | ---: | ---: | ---: |
| Convert XES to bXES | 2.654 ms | 25.211 ms | 278.870 ms |
| Convert bXES to XES | 1.568 ms | 13.037 ms | 167.172 ms |
| Load bXES | 0.165 ms | 0.667 ms | 5.822 ms |
| Load XES through bXES | 2.921 ms | 25.385 ms | 268.751 ms |
