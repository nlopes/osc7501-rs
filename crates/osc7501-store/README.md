# osc7501-store

Keep the current status of programs and tasks for a terminal panel or tab
indicator. This crate implements record storage for
[OSC 7501](https://www.superlogical.com/rex/docs/build/program-status), revision 0.4.

Works without `std`. Enable `alloc` to let the store own its storage, or provide
storage yourself to work without an allocator. The default feature set is empty.

## Keep a report

```toml
[dependencies]
osc7501-store = { version = "0.1", features = ["alloc"] }
```

The crate exposes its parser, so you do not need a separate parser dependency:

```rust
use osc7501_store::{
    MIN_HOST_CAPACITY, Store,
    parser::{Event, parse_sequence},
};

# #[cfg(feature = "alloc")]
fn main() -> Result<(), osc7501_store::Error> {
    let mut store = Store::new(MIN_HOST_CAPACITY)?;
    let input = b"\x1b]7501;state=done:app=cargo:msg=T0s=\x1b\\";
    if let Some(Event::Report(report)) = parse_sequence(input)? {
        store.apply(report)?;
    }
    if let Some(record) = store.get(None) {
        assert_eq!(record.message(), Some("OK"));
    }
    Ok(())
}
# #[cfg(not(feature = "alloc"))]
# fn main() {}
```

`Store::new(capacity)` allocates storage once. Store operations do not allocate
or grow that storage. The store frees it when dropped.

If you already use the producer, enable its `store-alloc` feature and import
`osc7501::store` instead. Its `store` feature exposes caller-provided storage
without enabling `alloc`.

## Keep reports another parser decoded

If something else already parses OSC 7501, such as libghostty-vt, build a
`DecodedReport` from its fields and call `apply_decoded`, or
`apply_decoded_with_changes` to observe changes. Records, eviction, and
clearing work the same as for parsed reports:

```rust
use osc7501_store::{
    DecodedReport, Slot, Store,
    parser::{AppId, Kind, RecordId, State},
};

# fn main() -> Result<(), Box<dyn std::error::Error>> {
let mut slots = [const { Slot::EMPTY }; 2];
let mut store = Store::from_slots(&mut slots)?;
let id = RecordId::new("deploy/us-east")?;
store.apply_decoded(
    DecodedReport::new(State::Blocked)
        .id(id)
        .app(AppId::new("terraform")?)
        .kind(Kind::Permission)
        .message("Apply 3 changes?"),
)?;
assert_eq!(
    store.get(Some(id)).and_then(|record| record.message()),
    Some("Apply 3 changes?")
);
# Ok(())
# }
```

The store checks decoded text with the parser's rules. Text over the decoded
size limits, or containing C0, DEL, or C1 controls, rejects the whole report,
clears included, before any record changes. A kind on a state other than
blocked, or progress outside working and blocked, is ignored.

### With libghostty-vt

libghostty-vt parses and validates OSC 7501 and answers support queries, but
leaves record keeping to you. Its `OnProgramStatus` effect (libghostty-rs after
0.2.2) delivers each report. This adapter maps one report into the store:

```rust,ignore
use libghostty_vt::effect::{ProgramStatus, ProgramStatusKind, ProgramStatusState};
use osc7501_store::{
    DecodedReport, Store,
    parser::{AppId, Kind, Progress, RecordId, State},
};

/// libghostty-vt reports an absent field as empty text.
fn present(bytes: &[u8]) -> Result<Option<&str>, std::str::Utf8Error> {
    std::str::from_utf8(bytes).map(|text| (!text.is_empty()).then_some(text))
}

fn apply_status(
    store: &mut Store<'_>,
    status: ProgramStatus<'_>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut report = match status.state()? {
        ProgramStatusState::Clear => DecodedReport::clear(),
        ProgramStatusState::Idle => DecodedReport::new(State::Idle),
        ProgramStatusState::Working => DecodedReport::new(State::Working),
        ProgramStatusState::Done => DecodedReport::new(State::Done),
        ProgramStatusState::Blocked => DecodedReport::new(State::Blocked),
        ProgramStatusState::Error => DecodedReport::new(State::Error),
        // A state from a later revision: ignore the report, as the parser does.
        _ => return Ok(()),
    };
    if let Some(id) = present(status.id())? {
        report = report.id(RecordId::new(id)?);
    }
    if let Some(app) = present(status.app())? {
        report = report.app(AppId::new(app)?);
    }
    if let Some(title) = present(status.title())? {
        report = report.title(title);
    }
    if let Some(message) = present(status.message())? {
        report = report.message(message);
    }
    report = match status.kind()? {
        ProgramStatusKind::Permission => report.kind(Kind::Permission),
        ProgramStatusKind::Question => report.kind(Kind::Question),
        ProgramStatusKind::Auth => report.kind(Kind::Auth),
        // None, or a kind from a later revision: absent.
        _ => report,
    };
    if let Some(progress) = status.progress() {
        report = report.progress(Progress::new(progress)?);
    }
    store.apply_decoded(report)?;
    Ok(())
}
```

Call it from `on_program_status`. A panic there aborts the process, so log
errors instead of unwrapping them. Effect handlers must be `'static`, so use
`Store::new` with the `alloc` feature. Some things to know:

- libghostty-vt has no absent text, so an explicitly empty title or message
  arrives as no title or message.
- A full reset (RIS) arrives as a root clear before `OnReset`, so the store
  needs no `on_full_reset` there. `Terminal::reset` sends no report; call
  `on_full_reset` yourself after it.
- Call `on_prompt` when `OnSemanticPrompt` reports a prompt start, and
  `on_process_exit` when the attached process exits.

## Provide storage without an allocator

Use the default features and supply slots with `Store::from_slots`:

```rust
use osc7501_store::{MIN_HOST_CAPACITY, Slot, Store};

# fn main() -> Result<(), osc7501_store::Error> {
let mut slots = [const { Slot::EMPTY }; MIN_HOST_CAPACITY];
let mut store = Store::from_slots(&mut slots)?;
# Ok(())
# }
```

This constructor is also available with `alloc` enabled. It starts empty,
even with reused slots. Choose storage that fits your memory budget,
especially on small stacks.
See the [storage measurements](https://github.com/nlopes/osc7501-rs/blob/main/docs/performance.md#record-store-memory)
for sizes and allocation checks.

## How records change

Each report replaces every explicit field. Omitted fields disappear.
The store copies and decodes all fields before changing records, so it can
retain reports after the parser's input is gone. Record views borrow the store.

- Clearing a task removes it and its slash-delimited descendants.
  Clearing root removes everything.
- `effective_app` finds the nearest app on the record or its ancestors,
  even when intermediate parents are absent.
- At capacity, a new record evicts the least recently updated record.
  Reads do not change that order; updating an existing record does not evict.
  Every set refreshes update order, even when its fields are unchanged.
- `apply` and the plain lifecycle methods update the store without collecting
  notifications. Use their `_with_changes` variants to observe changes.

Equal current records do not imply equal future behavior: update order also
determines eviction. Preserve report order when replaying input. Removing
unchanged updates or restoring records in an arbitrary order can change which
record is evicted next.

Both constructors accept capacities from 1 to 256 records, including root.
A conforming terminal host needs at least `MIN_HOST_CAPACITY` (64); smaller
stores are useful for tests.

## Observe record changes

Use `apply_with_changes` to keep a UI or a history of visible record states in
sync without copying and comparing the whole store. These notifications describe
changes to current records and resolved apps:

- An unchanged report emits no notification, but still refreshes eviction order.
- A child can receive a set notification because its ancestor's app changed,
  even when the child sent no report.

Keep the incoming reports and lifecycle events when you need every update or
must reproduce the store's eviction order. Change notifications alone cannot
restore that history.

The callback receives:

- `Change::Remove(record)` before a record is removed.
- `Change::Set { record, effective_app }` for each new record, changed explicit
  field, or changed inherited app. Each surviving record is delivered at most
  once, after the complete operation.

All removals precede sets. Order within either group is unspecified. Effective
apps reflect the final store, including ancestor insertion, replacement, and
eviction. An unchanged app value produces no descendant notification, even if
the ancestor supplying it changes.

This example maintains a view of states and resolved apps. Copy other fields
in the callback if your application needs them:

```rust
use std::collections::BTreeMap;
use osc7501_store::{Change, Slot, Store, parser::{Event, parse_body}};

# fn main() -> Result<(), osc7501_store::Error> {
let mut slots = [const { Slot::EMPTY }; 2];
let mut store = Store::from_slots(&mut slots)?;
let mut view = BTreeMap::new();
let mut update = |change: Change<'_>| match change {
    Change::Set { record, effective_app } => {
        let id = record.id().map(|id| id.as_str().to_owned());
        let app = effective_app.map(|app| app.as_str().to_owned());
        view.insert(id, (record.state(), app));
    }
    Change::Remove(record) => {
        let id = record.id().map(|id| id.as_str().to_owned());
        view.remove(&id);
    }
    _ => {}
};
for body in [b"state=done:id=build/test".as_slice(), b"state=working:app=cargo"] {
    if let Some(Event::Report(report)) = parse_body(body)? {
        store.apply_with_changes(report, &mut update)?;
    }
}
store.on_prompt_with_changes(&mut update);
# assert_eq!(view.len(), 1);
# assert_eq!(view.get(&Some("build/test".into())), Some(&(osc7501_store::parser::State::Done, None)));
# Ok(())
# }
```

The child inherits `cargo` when the root arrives. Prompt cleanup removes the
working root and updates the surviving child to have no effective app.
Use the same callback for every operation that affects an observed view,
including `on_prompt_with_changes`, `on_process_exit_with_changes`, and
`on_full_reset_with_changes`. Calling a plain method changes the store without
updating that view. If observation starts on a populated store, first initialize
the view from `iter()` and `effective_app()`.

The runnable [observer example](https://github.com/nlopes/osc7501-rs/blob/main/crates/osc7501-store/examples/observe.rs)
routes reports and lifecycle events through one handler. It copies selected
fields into an application-owned view, which remains usable after the store is
dropped.

Use `apply(report)`, `on_prompt()`, `on_process_exit()`, and `on_full_reset()`
when you do not need notifications; they avoid change detection.

Callbacks borrow records only for the call. Store operations remain allocation-free;
the map above allocates because it is application-owned. Change detection uses
bounded scratch storage for effective apps, and compares decoded field values.

## Handle terminal events

Your shell integration and escape-sequence handler supply these events.
The store does not infer them from reports or record ids.

| Event | What to do | Records kept |
| --- | --- | --- |
| New shell prompt | Call `on_prompt` | Idle, done, error |
| Attached process exits | Call `on_process_exit` | Idle, done, error |
| Full reset (RIS) | Call `on_full_reset` | None |
| Soft reset (DECSTR) or screen switch | No action | All |

One store represents one terminal. You own history, display, notifications,
and transport. Treat decoded text as plain, untrusted text.

## Run a terminal host example

From a repository checkout, run the
[host playground](https://github.com/nlopes/osc7501-rs/blob/main/crates/osc7501/examples/host.rs)
to see reports parsed from a fragmented stream and stored for display.

See the [development guide](https://github.com/nlopes/osc7501-rs/blob/main/DEVELOPMENT.md)
for running the host and observer examples, and for contributor checks.
See the [API documentation](https://docs.rs/osc7501-store) for the full interface.
