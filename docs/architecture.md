# Event-log architecture

The library entry points are in `psilopogon::event_log`. The CLI uses these same functions.

| Operation | Entry points |
| --- | --- |
| Load from a path | `load` detects the extension. `load_bxes` always uses the native archive reader. |
| Load archive bytes | `decode_bxes` returns the upstream decoded log and system metadata. |
| Convert bytes | `import_xes` returns archive bytes. `export_xes` writes to a caller-supplied writer. |
| Convert files | `convert` detects the direction. `convert_xes_to_bxes` and `convert_bxes_to_xes` select it explicitly. |
| Analyze | `statistics` takes a decoded `BxesEventLog` and applies checked arithmetic to weighted counts. |

XES paths pass through Ficus's XES reader and bXES writer, followed by the same native bXES decoder as archive inputs. The project uses the native PM-IDE event and variant types directly. Consumers can inspect events in order and use `traces_count` without materializing repeated traces.

PM-IDE provides XES parsing and serialization, conversions between its domain types, and bXES archive reading and writing. Psilopogon provides format dispatch, validation, conversion coordination, output file handling, statistics, and the CLI. Both PM-IDE crates come from the same commit under the [upstream MIT license](https://github.com/PM-IDE/workspace/blob/4cc4d5c32aa68797fdc6314bd220afdf8fc89c67/LICENSE).

## Conversion behavior

The pinned XES reader can skip unsupported content. The import layer first checks the XML structure and scalar values, normalizes paired scalar tags and self-closing containers for Ficus, and supplies decoded extension and classifier metadata. It accepts unprefixed element names, with an optional default namespace. It rejects nested attributes, duplicate payload keys, quoted classifier keys, late global scopes, XES trace attributes, leap-second timestamps, and dates outside the bXES timestamp range. XML container attributes such as `xes.version` are outside the stored log payload.

Ficus creates one bXES variant per input XES trace with count one. Native bXES archives may describe many traces with one variant. Ficus's reverse converter returns one XES trace per variant, and its writer omits empty traces. Psilopogon decodes the archive with bXES to get the counts, reuses the Ficus conversion and serialization for log metadata and nonempty traces, and writes each serialized trace the number of times specified. Empty traces are written explicitly. The current public Ficus conversion API requires the second archive decode. Output repeats are streamed, and memory use for serialization is based on the stored variants.

Event globals are present as defaults in the bXES metadata. Ficus omits event payload entries equal to a global default while preserving explicit overrides. A global `concept:name` or `time:timestamp` also supplies the native event field when the event omits it.

Native bXES decoding retains trace variant metadata. Export rejects variant metadata because the Ficus XES writer would drop it. Null, artifact, driver and software-event values, nonfinite floats and unsigned integers outside the signed 64-bit range are also rejected during export. XES normalizes supported integer and float widths and preserves date instants. Native bXES loads expose storage descriptors.

File conversion stages its output in the destination directory and uses a no-clobber publish operation. Byte-oriented APIs require no user-managed temporary files. The upstream bXES library uses temporary files internally for ZIP extraction and archive writing.

Some malformed bXES payloads trigger panics in upstream decoding. The library converts unwindable failures to errors. Allocation failures and resource limits of the upstream archive decoder remain upstream concerns.
