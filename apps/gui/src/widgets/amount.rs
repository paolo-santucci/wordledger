//! C32: the one formatter of the amounts and of the figures that may not be
//! known. It only places separators, signs and words around the text the backend
//! sent; it computes nothing.

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_decimal};
use wl_backend_api::{Amount, Availability, Language};

use crate::i18n::catalog;

/// Text that is not a decimal is shown as it came.
pub fn amount(amount: &Amount, language: Language) -> String {
    if amount.amount.is_empty() {
        return not_available(language);
    }
    let format = RegionalFormat::for_language(language);
    let number = format_decimal(format, &amount.amount);
    let number = number.unwrap_or_else(|_| amount.amount.clone());
    format!("{number} {}", amount.currency)
}

/// A figure the backend could not know is never zero.
pub fn available(figure: &Availability<Amount>, language: Language) -> String {
    match figure {
        Availability::Available(known) => amount(known, language),
        Availability::Unavailable(_) => not_available(language),
    }
}

/// An exchange difference, positive for a gain: its sign and its word, so that
/// colour is never needed. No difference has neither.
pub fn gain_or_loss(figure: &Availability<Amount>, language: Language) -> String {
    let Availability::Available(known) = figure else {
        return not_available(language);
    };
    let (negative, digits) = match known.amount.strip_prefix('-') {
        Some(digits) => (true, digits),
        None => (false, known.amount.as_str()),
    };
    let unsigned = Amount {
        currency: known.currency.clone(),
        amount: digits.to_owned(),
    };
    let shown = amount(&unsigned, language);
    if !digits.bytes().any(|digit| matches!(digit, b'1'..=b'9')) {
        return shown;
    }
    let (sign, word) = if negative {
        ('\u{2212}', "shell.value.loss")
    } else {
        ('+', "shell.value.gain")
    };
    format!("{sign}{shown} ({})", catalog(language).tr(word))
}

fn not_available(language: Language) -> String {
    catalog(language).tr("shell.value.unavailable").to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::UnavailableReason;

    fn money(amount: &str, currency: &str) -> Amount {
        Amount {
            currency: currency.to_owned(),
            amount: amount.to_owned(),
        }
    }

    fn known(amount: &str) -> Availability<Amount> {
        Availability::Available(money(amount, "EUR"))
    }

    fn both(figure: impl Fn(Language) -> String) -> [String; 2] {
        [Language::It, Language::En].map(figure)
    }

    #[test]
    fn separators_follow_the_language_and_the_scale_is_kept() {
        let shown = |text, currency| both(|language| amount(&money(text, currency), language));
        assert_eq!(shown("1234.56", "EUR"), ["1.234,56 EUR", "1,234.56 EUR"]);
        assert_eq!(shown("1234567", "JPY"), ["1.234.567 JPY", "1,234,567 JPY"]);
        assert_eq!(shown("1234.500", "KWD"), ["1.234,500 KWD", "1,234.500 KWD"]);
        assert_eq!(shown("-1234.56", "EUR"), ["-1.234,56 EUR", "-1,234.56 EUR"]);
    }

    #[test]
    fn an_unavailable_figure_is_words_and_never_zero() {
        use UnavailableReason as U;
        for reason in [
            U::NetOnlyMovement,
            U::LegacyWithoutRate,
            U::NoValuationRate,
            U::UnknownCurrency,
            U::NotApplicable,
        ] {
            let figure = Availability::Unavailable(reason);
            let expected = ["Non disponibile", "Not available"];
            assert_eq!(both(|language| available(&figure, language)), expected);
            assert_eq!(both(|language| gain_or_loss(&figure, language)), expected);
        }
    }

    #[test]
    fn an_amount_without_text_is_unavailable() {
        assert_eq!(amount(&money("", "XTS"), Language::En), "Not available");
    }

    #[test]
    fn a_known_figure_reads_as_its_amount() {
        let figure = known("0.00");
        assert_eq!(
            both(|language| available(&figure, language)),
            ["0,00 EUR", "0.00 EUR"]
        );
    }

    #[test]
    fn a_gain_and_a_loss_carry_a_sign_and_a_word() {
        let shown = |text| both(|language| gain_or_loss(&known(text), language));
        assert_eq!(
            shown("1030.00"),
            ["+1.030,00 EUR (utile)", "+1,030.00 EUR (gain)"]
        );
        assert_eq!(
            shown("-0.05"),
            ["\u{2212}0,05 EUR (perdita)", "\u{2212}0.05 EUR (loss)"]
        );
    }

    #[test]
    fn no_difference_has_neither_sign_nor_word() {
        for zero in ["0", "0.00", "-0.000"] {
            let shown = gain_or_loss(&known(zero), Language::En);
            assert_eq!(shown, format!("{} EUR", zero.trim_start_matches('-')));
        }
    }
}
