# AGENTS.md

## Project goal

Implement conformance checking algorithms in Rust for subsequent integration with PM-IDE. The project compares event logs against process models and provides conformance metrics and deviation diagnostics.

Planned algorithms (not part of the initial implementation):

- Token-Based Replay.
- Alignments using A* (Petri nets and Declare models as appropriate).
- Projection Conformance Checking.
- Declare/LTL rule checking.

## Architecture requirements

- bXES is the primary event log storage and input format.
- XES is a supported import/export format. XES input must be converted to bXES before entering the normal bXES loading pipeline.
- Reuse existing PM-IDE functionality rather than implementing XES/bXES serialization from scratch.
- Keep file I/O, format conversion, in-memory log representation, CLI and conformance algorithms separate.
- Algorithms must not depend on file paths, XML parsing, binary serialization or CLI arguments.
- Prefer existing compatible domain types over duplicate representations. Preserve trace multiplicities, event ordering and activity identity. Do not expand compressed variants unnecessarily.
- Keep the implementation simple. Do not introduce speculative abstractions, empty algorithm modules or a multi-crate workspace without a demonstrated need.
- Follow existing repository conventions. Inspect existing code and preserve unrelated changes.

## Current task: event log infrastructure (MVP 0.1)

### 1. Inspect upstream and local project

Upstream: https://github.com/PM-IDE/workspace

Relevant paths (verify against the selected revision):

- `bxes/src/rust/bxes/`
- `Ficus/src/rust/ficus/Cargo.toml`
- `Ficus/src/rust/ficus/src/event_log/xes/`
- `Ficus/src/rust/ficus/src/event_log/bxes/xes_to_bxes_converter.rs`
- `Ficus/src/rust/ficus/src/event_log/bxes/bxes_to_xes_converter.rs`
- `Ficus/src/rust/ficus/src/pipelines/xes_parts.rs`

Inspect Cargo manifests, public interfaces, existing tests, license and Rust toolchain requirements. Confirm the actual API rather than assuming function signatures. Ficus currently uses Rust edition 2024 in the previously inspected manifest.

### 2. Integrate dependencies

Prefer Cargo Git dependencies pinned to the same verified upstream commit (`rev`). Use `ficus` for existing XES parsing/writing and conversion; add a direct `bxes` dependency if the project needs its native reader or domain types. Ficus already depends on bXES internally.

Candidate configuration (replace the placeholder with a real verified commit):

```toml
[dependencies]
ficus = { git = "https://github.com/PM-IDE/workspace.git", rev = "<commit>" }
bxes = { git = "https://github.com/PM-IDE/workspace.git", rev = "<commit>" }
```

Verify with `cargo check` and inspect `cargo tree` for incompatible duplicate versions. Do not copy upstream source by default. If Git dependencies cannot build, diagnose the cause and consider a pinned local checkout/path dependency. Do not silently vendor, fork or rewrite upstream code; document the blocker and obtain approval before adopting such a fallback. Respect upstream license and attribution requirements.

### 3. Implement event log loading and conversion

Expose a small library API for:

- loading a bXES log;
- importing XES into bXES;
- loading either format through one entry point;
- explicitly converting XES to bXES and bXES to XES.

Use existing public APIs where possible, including the verified upstream names `write_event_log_to_bxes`, `write_event_log_to_bxes_bytes`, `read_bxes_into_xes_log` and `read_bxes_into_xes_log_from_bytes`. Inspect native bXES reader APIs and prefer them for the normal loading path when suitable.

For automatic XES import, prefer an in-memory bXES representation if supported; otherwise use a safely managed temporary file. Do not create persistent files implicitly. Explicit conversion must write the requested output and must not silently overwrite an existing file. Reject unsupported formats and report actionable errors. Avoid `unwrap`, `expect` and panics in production input handling.

Preserve the distinction between stored bXES bytes and a decoded in-memory event log. Do not convert bXES back to XES merely to run future algorithms.

### 4. Check upstream conversion limitations

Previously inspected upstream code writes each XES trace with `traces_count: 1` and empty variant metadata. Its reverse converter iterates over variants and pushes one XES trace per variant without explicitly using `traces_count`.

Verify these observations against the pinned revision and write regression tests for trace multiplicity and metadata preservation. Test a native bXES fixture containing a variant with `traces_count > 1`; an ordinary XES round-trip alone may not expose the issue. Also inspect global/default attributes, timestamps and supported attribute types.

Do not silently lose data or claim lossless conversion if upstream does not guarantee it. Preserve multiplicity in the normal bXES loading path. If export needs a workaround, keep it narrow, test it, and document any remaining limitations. Do not modify upstream code without approval.

### 5. CLI

Provide a minimal CLI (reuse the existing CLI if present):

```sh
cargo run -- convert input.xes output.bxes
cargo run -- convert input.bxes output.xes
cargo run -- info input.bxes
cargo run -- info input.xes
```

`info` should report the number of traces (including multiplicities), total events (weighted by multiplicity), unique activity names and unique activity-sequence variants. Document the activity identity convention (initially event names unless the project already defines a classifier). Use checked arithmetic or otherwise handle overflow. Invalid input must produce a useful error and a nonzero exit status.

### 6. Suggested layout

Adapt to the existing repository rather than restructuring unnecessarily.

```text
src/
  lib.rs
  main.rs
  event_log/
    mod.rs
    loader.rs
    conversion.rs
    error.rs
    stats.rs
tests/
  fixtures/
  conversion.rs
  loading.rs
  stats.rs
benches/
  conversion.rs
docs/
  architecture.md
  benchmarks.md
```

Use idiomatic Rust, `Result` for fallible operations, clear module boundaries and minimal dependencies. Keep third-party API details within the event log integration layer where practical.

### 7. Tests

Create small deterministic fixtures with known expected values. Test:

- XES and bXES loading independently, including an upstream-compatible bXES fixture.
- XES -> bXES and bXES -> XES conversion.
- Semantic round-trip equality for supported data (not XML byte equality).
- Multiple traces, repeated traces, variant multiplicities greater than one, event ordering and boundaries.
- Unicode activity names, timestamps and supported attribute values/types.
- Empty logs, malformed files, missing files and unsupported formats.
- Statistics and equivalent results from both input formats.
- CLI success and failure behavior.

Use independent expected values rather than deriving all expectations from the implementation under test. Document fixture provenance. Keep large generated datasets out of Git. Do not weaken assertions to hide upstream limitations; explicitly report unsupported behavior and its impact.

### 8. Initial benchmarks

Measure XES -> bXES and bXES -> XES conversion time, native bXES loading time, XES import time and file sizes. Use release builds and reproducible deterministic datasets (for example 1,000, 10,000 and 100,000 events; larger if practical). Separate I/O-inclusive measurements from in-memory measurements and do not conflate import time with future conformance checking time.

Use Criterion or an existing benchmark framework. Record hardware, OS, Rust version, upstream revision, dataset generation parameters, trace/event counts and measurement methodology. Record peak memory only if measured reliably. Store actual measured results in `docs/benchmarks.md`; never fabricate results or present unexecuted benchmarks as measured.

### 9. Documentation and completion

Update README with setup, build, CLI examples, test and benchmark commands, upstream dependency revision, supported formats and known limitations. Document the architecture and the boundary between reused PM-IDE code and original course-project code.

Run:

```sh
cargo fmt --all -- --check
cargo check --all-targets
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

Run the benchmark target separately as appropriate. Fix issues in project-owned code; report upstream/toolchain failures rather than hiding them. Do not claim a command passed unless it actually ran successfully.

The initial task is complete when both formats can be loaded, explicit conversions work for the documented supported data, trace multiplicities are preserved for analysis, statistics are verified, tests pass, and reproducible initial benchmark results are recorded (or execution blockers are explicitly documented).

## Scope and working rules

- Do not implement conformance algorithms, model discovery, a GUI, a server, Kafka integration or unrelated features in this task.
- Do not commit credentials, private datasets, generated build outputs or large benchmark files.
- Do not push, publish or modify remote repositories unless explicitly requested.
- Keep changes focused. Report assumptions, dependency choices, upstream limitations, test results, benchmark results and unresolved blockers in the final implementation summary.
