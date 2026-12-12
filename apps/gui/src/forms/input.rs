//! Reads typed entries in the regional format of the interface language. An
//! entry that cannot be read is a field error, never another value.

use wl_backend_api::{
    CivilDate, CivilDateTime, FieldError, FieldId, FieldReason, Language,
    input::{ForLanguage, RegionalFormat, parse_date, parse_date_time, parse_decimal},
};

/// Reads the entries of one form and collects what cannot be read.
pub struct Input {
    format: RegionalFormat,
    errors: Vec<FieldError>,
}

impl Input {
    pub fn new(language: Language) -> Self {
        Self {
            format: RegionalFormat::for_language(language),
            errors: Vec::new(),
        }
    }

    /// The canonical decimal. A blank entry is absent, here and below.
    pub fn decimal(&mut self, field: FieldId, text: &str) -> Option<String> {
        self.read(field, text, parse_decimal)
    }

    pub fn date(&mut self, field: FieldId, text: &str) -> Option<CivilDate> {
        self.read(field, text, parse_date)
    }

    pub fn date_time(&mut self, field: FieldId, text: &str) -> Option<CivilDateTime> {
        self.read(field, text, parse_date_time)
    }

    /// The request, unless some entry could not be read.
    pub fn finish<R>(self, request: R) -> Result<R, Vec<FieldError>> {
        if self.errors.is_empty() {
            Ok(request)
        } else {
            Err(self.errors)
        }
    }

    fn read<V, E>(
        &mut self,
        field: FieldId,
        text: &str,
        parse: fn(RegionalFormat, &str) -> Result<V, E>,
    ) -> Option<V> {
        let text = text.trim();
        if text.is_empty() {
            return None;
        }
        let value = parse(self.format, text).ok();
        if value.is_none() {
            self.errors.push(FieldError {
                field,
                reason: FieldReason::Malformed,
            });
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(language: Language, text: &str) -> Result<Option<String>, Vec<FieldError>> {
        let mut input = Input::new(language);
        let value = input.decimal(FieldId::ClientName, text);
        input.finish(value)
    }

    #[test]
    fn decimals_follow_the_language_and_become_canonical() {
        let canonical = Ok(Some("1234.5".to_owned()));
        assert_eq!(read(Language::It, " 1.234,5 "), canonical);
        assert_eq!(read(Language::En, "1,234.5"), canonical);
    }

    #[test]
    fn a_blank_field_is_absent_and_not_zero() {
        assert_eq!(read(Language::It, "  "), Ok(None));
        assert_eq!(read(Language::It, "0"), Ok(Some("0".to_owned())));
    }

    #[test]
    fn a_decimal_point_is_never_reinterpreted_in_italian() {
        let refused = vec![FieldError {
            field: FieldId::ClientName,
            reason: FieldReason::Malformed,
        }];
        assert_eq!(read(Language::It, "1.5"), Err(refused.clone()));
        assert_eq!(read(Language::En, "1,5"), Err(refused));
    }

    #[test]
    fn dates_and_times_are_read_as_day_month_year() {
        let mut input = Input::new(Language::En);
        let date = input.date(FieldId::ClientName, "02/03/2026");
        let at = input.date_time(FieldId::ClientNotes, "02/03/2026 09:30");
        assert_eq!(date.map(|d| (d.day(), d.month())), Some((2, 3)));
        assert_eq!(at.map(|at| (at.hour(), at.minute())), Some((9, 30)));
        assert_eq!(input.finish(()), Ok(()));
    }
}
