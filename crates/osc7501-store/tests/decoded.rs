//! Reports whose text was already decoded, such as libghostty-vt program status.
use osc7501_store::{
    DecodedReport, Error, Record, Slot, Store,
    parser::{
        self, AppId, Event, Kind, Limit, MAX_MESSAGE, MAX_TITLE, Progress, RecordId, State,
        parse_body,
    },
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn apply(store: &mut Store<'_>, body: &[u8]) -> Result<(), Error> {
    match parse_body(body)? {
        Some(Event::Report(report)) => store.apply(report),
        _ => Err(parser::Error::Framing.into()),
    }
}

#[test]
fn decoded_fields_become_a_record() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 2];
    let mut store = Store::from_slots(&mut slots)?;
    let id = RecordId::new("build/test")?;
    store.apply_decoded(
        DecodedReport::new(State::Blocked)
            .id(id)
            .app(AppId::new("cargo")?)
            .kind(Kind::Permission)
            .progress(Progress::new(40)?)
            .title("Tests")
            .message("Run 12 tests? ✅"),
    )?;

    let record = store.get(Some(id)).ok_or("missing record")?;
    assert_eq!(record.state(), State::Blocked);
    assert_eq!(record.id(), Some(id));
    assert_eq!(record.app().map(AppId::as_str), Some("cargo"));
    assert_eq!(record.kind(), Some(Kind::Permission));
    assert_eq!(record.progress().map(Progress::get), Some(40));
    assert_eq!(record.title(), Some("Tests"));
    assert_eq!(record.message(), Some("Run 12 tests? ✅"));
    assert_eq!(store.len(), 1);
    Ok(())
}

#[test]
fn omitted_and_explicitly_empty_text_stay_distinct() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 1];
    let mut store = Store::from_slots(&mut slots)?;
    store.apply_decoded(DecodedReport::new(State::Done).title(""))?;
    let record = store.get(None).ok_or("missing root")?;
    assert_eq!(record.title(), Some(""));
    assert_eq!(record.message(), None);
    Ok(())
}

#[test]
fn kind_and_progress_apply_only_to_the_states_that_use_them() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 1];
    let mut store = Store::from_slots(&mut slots)?;
    let expected = [
        (State::Idle, None, None),
        (State::Working, None, Some(50)),
        (State::Blocked, Some(Kind::Auth), Some(50)),
        (State::Done, None, None),
        (State::Error, None, None),
    ];
    for (state, kind, progress) in expected {
        store.apply_decoded(
            DecodedReport::new(state)
                .kind(Kind::Auth)
                .progress(Progress::new(50)?),
        )?;
        let record = store.get(None).ok_or("missing root")?;
        assert_eq!(record.kind(), kind, "{state:?}");
        assert_eq!(record.progress().map(Progress::get), progress, "{state:?}");
    }
    Ok(())
}

#[test]
fn clear_removes_the_addressed_subtree() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 4];
    let mut store = Store::from_slots(&mut slots)?;
    for body in [
        b"state=done:id=build".as_slice(),
        b"state=done:id=build/test",
        b"state=done:id=builder",
    ] {
        apply(&mut store, body)?;
    }
    store.apply_decoded(DecodedReport::clear().id(RecordId::new("build")?))?;
    assert_eq!(store.len(), 1);
    assert!(store.get(Some(RecordId::new("builder")?)).is_some());

    store.apply_decoded(DecodedReport::clear())?;
    assert!(store.is_empty());
    Ok(())
}

#[test]
fn text_limits_count_bytes() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 1];
    let mut store = Store::from_slots(&mut slots)?;
    let title = "é".repeat(MAX_TITLE / 2);
    let message = "🦀".repeat(MAX_MESSAGE / 4);
    store.apply_decoded(
        DecodedReport::new(State::Done)
            .title(&title)
            .message(&message),
    )?;
    let record = store.get(None).ok_or("missing root")?;
    assert_eq!(record.title(), Some(title.as_str()));
    assert_eq!(record.message(), Some(message.as_str()));

    let long_title = format!("{title}é");
    assert!(matches!(
        store.apply_decoded(DecodedReport::new(State::Error).title(&long_title)),
        Err(Error::Parser(parser::Error::Limit(Limit::Title)))
    ));
    let long_message = format!("{message}!");
    assert!(matches!(
        store.apply_decoded(DecodedReport::new(State::Error).message(&long_message)),
        Err(Error::Parser(parser::Error::Limit(Limit::Message)))
    ));
    assert_eq!(store.get(None).map(Record::state), Some(State::Done));
    Ok(())
}

#[test]
fn control_characters_reject_the_report() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 1];
    let mut store = Store::from_slots(&mut slots)?;
    for control in ['\0', '\n', '\u{1b}', '\u{7f}', '\u{85}', '\u{9f}'] {
        let text = format!("a{control}b");
        for report in [
            DecodedReport::new(State::Error).title(&text),
            DecodedReport::new(State::Error).message(&text),
        ] {
            assert!(
                matches!(
                    store.apply_decoded(report),
                    Err(Error::Parser(parser::Error::ControlCharacter))
                ),
                "{control:?}"
            );
        }
    }
    assert!(store.is_empty());

    // Invisible formatting is not a control character; hosts handle it on display.
    store.apply_decoded(DecodedReport::new(State::Done).message("\u{200f}ok"))?;
    assert_eq!(
        store.get(None).and_then(Record::message),
        Some("\u{200f}ok")
    );
    Ok(())
}

#[test]
fn rejected_reports_neither_clear_nor_evict() -> TestResult {
    let mut slots = [const { Slot::EMPTY }; 1];
    let mut store = Store::from_slots(&mut slots)?;
    apply(&mut store, b"state=working:app=cargo")?;

    let invalid = "\u{7}";
    assert!(
        store
            .apply_decoded(DecodedReport::clear().message(invalid))
            .is_err()
    );
    assert!(
        store
            .apply_decoded(
                DecodedReport::new(State::Done)
                    .id(RecordId::new("new")?)
                    .title(invalid)
            )
            .is_err()
    );
    let mut notified = false;
    assert!(
        store
            .apply_decoded_with_changes(DecodedReport::clear().title(invalid), |_| notified = true)
            .is_err()
    );
    assert!(!notified);

    let record = store.get(None).ok_or("root was removed")?;
    assert_eq!(record.state(), State::Working);
    assert_eq!(store.len(), 1);
    Ok(())
}
