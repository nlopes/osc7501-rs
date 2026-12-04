use crate::parser::{
    Action, AppId, Error, Kind, Limit, MAX_MESSAGE, MAX_TITLE, Progress, RecordId, State,
};

/// A report whose title and message are already decoded.
///
/// Use this when another parser handles OSC 7501, such as the program status
/// callback in libghostty-vt. Apply it with
/// [`Store::apply_decoded`](crate::Store::apply_decoded).
///
/// The store applies the same rules as for parsed reports: text over the
/// decoded size limits or containing C0, DEL, or C1 controls rejects the whole
/// report, clears included, before any record changes. A kind on a state other
/// than blocked, or progress outside working and blocked, is ignored.
///
/// `None` means absent, not "keep the prior value": each report replaces every
/// field of its record.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct DecodedReport<'a> {
    pub(crate) action: Action,
    pub(crate) id: Option<RecordId<'a>>,
    pub(crate) app: Option<AppId<'a>>,
    pub(crate) title: Option<&'a str>,
    pub(crate) message: Option<&'a str>,
    pub(crate) kind: Option<Kind>,
    pub(crate) progress: Option<Progress>,
}

impl<'a> DecodedReport<'a> {
    /// Begins a complete replacement for the root record.
    #[must_use]
    pub const fn new(state: State) -> Self {
        Self::action(Action::Set(state))
    }

    /// Removes the addressed subtree, or all records when no id is supplied.
    #[must_use]
    pub const fn clear() -> Self {
        Self::action(Action::Clear)
    }

    const fn action(action: Action) -> Self {
        Self {
            action,
            id: None,
            app: None,
            title: None,
            message: None,
            kind: None,
            progress: None,
        }
    }

    /// Addresses a child record instead of root.
    #[must_use]
    pub const fn id(mut self, id: RecordId<'a>) -> Self {
        self.id = Some(id);
        self
    }

    /// Sets the explicit application identifier, before ancestor inheritance.
    #[must_use]
    pub const fn app(mut self, app: AppId<'a>) -> Self {
        self.app = Some(app);
        self
    }

    /// Sets the decoded label. Empty text is present, unlike an omitted title.
    #[must_use]
    pub const fn title(mut self, title: &'a str) -> Self {
        self.title = Some(title);
        self
    }

    /// Sets the decoded message. Empty text is present, unlike an omitted message.
    #[must_use]
    pub const fn message(mut self, message: &'a str) -> Self {
        self.message = Some(message);
        self
    }

    /// Sets the blocking reason, kept only for blocked records.
    #[must_use]
    pub const fn kind(mut self, kind: Kind) -> Self {
        self.kind = Some(kind);
        self
    }

    /// Sets the percentage, kept only for working and blocked records.
    #[must_use]
    pub const fn progress(mut self, progress: Progress) -> Self {
        self.progress = Some(progress);
        self
    }

    pub(crate) fn validate(&self) -> Result<(), Error> {
        if let Some(title) = self.title {
            text(title, MAX_TITLE, Limit::Title)?;
        }
        if let Some(message) = self.message {
            text(message, MAX_MESSAGE, Limit::Message)?;
        }
        Ok(())
    }
}

// The parser applies the same rules after decoding base64. `char::is_control`
// is exactly C0, DEL, and C1.
fn text(value: &str, max: usize, limit: Limit) -> Result<(), Error> {
    if value.len() > max {
        return Err(Error::Limit(limit));
    }
    if value.chars().any(char::is_control) {
        return Err(Error::ControlCharacter);
    }
    Ok(())
}
