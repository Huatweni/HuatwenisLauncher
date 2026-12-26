//! Rows the host adds to the window beside the catalog's: options whose
//! number and choices differ from engine to engine, named by their key.

use crate::host::LockReason;
use crate::settings::{Control, When};

pub const MAX_EXTRAS: usize = 250;

/// What the host hears for a `Press` row: it was chosen, or its default is wanted. Its one option is what it shows.
pub const PRESSED: u16 = 0;
pub const PUT_BACK: u16 = 1;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtraRow {
    pub key: &'static str,
    pub label: String,
    pub help: String,
    pub options: Vec<String>,
    /// The option the row holds.
    pub value: u16,
    pub default: u16,
    /// `Choice`, `Toggle` (two options, off first), `Slider` or `Press` ([`PRESSED`], [`PUT_BACK`]).
    pub control: Control,
    pub when: When,
    /// Changed in this run and waiting for the next start.
    pub pending: bool,
    pub locked: Option<LockReason>,
    /// The heading on the Expert tab, for a key [`crate::settings::LAYOUT`] does not place.
    pub group: &'static str,
}

impl ExtraRow {
    pub fn last(&self) -> u16 {
        (self.options.len().max(1) - 1) as u16
    }

    pub fn text(&self) -> &str {
        self.options.get(usize::from(self.value)).map_or("", String::as_str)
    }

    pub fn is_on(&self) -> bool {
        self.value != 0
    }

    pub fn stepped(&self, delta: i32, wrap: bool) -> u16 {
        let n = i32::from(self.last()) + 1;
        let v = i32::from(self.value) + delta;
        (if wrap { v.rem_euclid(n) } else { v.clamp(0, n - 1) }) as u16
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Extras {
    rows: Vec<ExtraRow>,
    /// The host's rows are the whole list ([`crate::settings::NATIVE`]), not an
    /// addition to the catalog's.
    pub own: bool,
}

impl Extras {
    /// Keeps the first row of every key, up to [`MAX_EXTRAS`], and drops rows without options.
    pub fn new(rows: impl IntoIterator<Item = ExtraRow>) -> Self {
        let mut kept: Vec<ExtraRow> = Vec::new();
        for mut row in rows {
            if row.options.is_empty() || kept.len() == MAX_EXTRAS || kept.iter().any(|k| k.key == row.key) {
                continue;
            }
            row.value = row.value.min(row.last());
            row.default = row.default.min(row.last());
            kept.push(row);
        }
        Self { rows: kept, own: false }
    }

    /// The host's rows as the whole list.
    pub fn whole(rows: impl IntoIterator<Item = ExtraRow>) -> Self {
        Self { own: true, ..Self::new(rows) }
    }

    pub fn rows(&self) -> &[ExtraRow] {
        &self.rows
    }

    pub fn get(&self, i: u8) -> Option<&ExtraRow> {
        self.rows.get(usize::from(i))
    }

    pub fn find(&self, key: &str) -> Option<u8> {
        self.rows.iter().position(|r| r.key == key).and_then(|i| u8::try_from(i).ok())
    }

    pub(crate) fn show(&mut self, i: u8, value: u16) {
        if let Some(row) = self.rows.get_mut(usize::from(i)) {
            row.value = value.min(row.last());
        }
    }
}

#[cfg(test)]
pub(crate) fn sample(key: &'static str, options: &[&str], value: u16, control: Control) -> ExtraRow {
    ExtraRow {
        key,
        label: key.replace('_', " "),
        help: "Says what it does.".into(),
        options: options.iter().map(|&o| o.into()).collect(),
        value,
        default: 0,
        control,
        when: When::Now,
        pending: false,
        locked: None,
        group: "Other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_shows_once_and_values_stay_inside_the_options() {
        let extras = Extras::new([
            sample("a", &["x", "y"], 9, Control::Choice),
            sample("a", &["z"], 0, Control::Choice),
            sample("empty", &[], 0, Control::Choice),
        ]);
        assert_eq!(extras.rows().len(), 1);
        let row = extras.get(0).expect("row");
        assert_eq!((row.value, row.text()), (1, "y"));
        assert_eq!((row.stepped(1, true), row.stepped(1, false)), (0, 1));
        assert_eq!((extras.find("a"), extras.find("empty")), (Some(0), None));
    }
}
