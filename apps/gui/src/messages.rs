//! Bilingual catalog entries of the failures the GUI can show.

use wl_backend_api::BackendError;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
    Backend(BackendError),
    /// The worker thread that owns the backend could not be started or reached.
    BackendUnavailable,
}

impl From<BackendError> for Failure {
    fn from(error: BackendError) -> Self {
        Self::Backend(error)
    }
}

impl Failure {
    pub fn message(self, english: bool) -> &'static str {
        let (italian, in_english) = match self {
            Self::Backend(error) => backend_messages(error),
            Self::BackendUnavailable => (
                "Servizio locale non disponibile",
                "Local service unavailable",
            ),
        };
        if english { in_english } else { italian }
    }
}

/// Italian and English catalog entry of each backend failure.
fn backend_messages(error: BackendError) -> (&'static str, &'static str) {
    use BackendError as E;
    match error {
        E::AccessDenied => (
            "Operazione non consentita dalla policy corrente",
            "Operation not allowed by the current policy",
        ),
        E::Conflict => (
            "Conflitto di revisione: i dati sono cambiati",
            "Revision conflict: data changed",
        ),
        E::InvalidValue => ("Valore non valido", "Invalid value"),
        E::Storage => (
            "Archivio locale non disponibile",
            "Local storage unavailable",
        ),
        E::Busy => (
            "I dati sono in uso da un'altra operazione. Riprova",
            "The data is in use by another operation. Try again",
        ),
        E::DatasetNotInitialized => (
            "L'archivio dati non è ancora stato creato",
            "The dataset has not been created yet",
        ),
        E::SchemaUpgradeRequired => (
            "L'archivio dati deve essere aggiornato",
            "The dataset must be upgraded",
        ),
        E::SchemaTooNew => (
            "L'archivio dati è stato creato da una versione più recente di WordLegger",
            "The dataset was created by a newer version of WordLegger",
        ),
        E::SchemaChecksumMismatch => (
            "La struttura dell'archivio dati non corrisponde a quella prevista",
            "The dataset structure does not match the expected one",
        ),
        E::DatasetForeign => (
            "Il file non è un archivio dati di WordLegger",
            "The file is not a WordLegger dataset",
        ),
        E::DatasetDamaged => (
            "L'archivio dati è danneggiato o incompleto",
            "The dataset is damaged or incomplete",
        ),
        E::PermissionDenied => (
            "Permessi insufficienti per accedere ai file",
            "Insufficient permissions to access the files",
        ),
        E::DiskFull => ("Spazio su disco esaurito", "The disk is full"),
        E::NeedsReview => (
            "Valore da verificare: è disponibile in sola lettura",
            "This value needs review and is read-only",
        ),
        E::ArithmeticOverflow => (
            "Il calcolo supera i limiti consentiti",
            "The calculation exceeds the supported range",
        ),
        E::UnknownCurrency => ("Valuta sconosciuta", "Unknown currency"),
        E::CurrencyMismatch => ("Le valute non coincidono", "The currencies do not match"),
        E::ConfirmationRequired => (
            "È necessaria una conferma esplicita",
            "Explicit confirmation is required",
        ),
        E::PreOperationBackupFailed => (
            "Copia di sicurezza preliminare non riuscita: operazione annullata",
            "The safety backup failed: the operation was not performed",
        ),
        E::SyntheticRequired => (
            "Operazione consentita solo su dati sintetici",
            "This operation is allowed only on synthetic data",
        ),
        E::DatasetNotEmpty => (
            "L'archivio dati contiene già dei record",
            "The dataset already contains records",
        ),
        E::ArchiveRejected(_) => (
            "L'archivio di backup non ha superato la verifica",
            "The backup archive failed verification",
        ),
        E::DestinationRejected(_) => (
            "Destinazione di backup non utilizzabile",
            "This backup destination cannot be used",
        ),
        E::IdentityLocationRejected(_) => (
            "Posizione non utilizzabile per il file di identità",
            "This location cannot be used for the identity file",
        ),
        E::RecipientInvalid => (
            "Destinatario di cifratura mancante o non valido",
            "The encryption recipient is missing or invalid",
        ),
        E::Cancelled => ("Operazione annullata", "Operation cancelled"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use wl_backend_api::{ArchiveRejection, PathRejection};

    const EVERY_BACKEND_ERROR: [BackendError; 26] = [
        BackendError::AccessDenied,
        BackendError::Conflict,
        BackendError::InvalidValue,
        BackendError::Storage,
        BackendError::Busy,
        BackendError::DatasetNotInitialized,
        BackendError::SchemaUpgradeRequired,
        BackendError::SchemaTooNew,
        BackendError::SchemaChecksumMismatch,
        BackendError::DatasetForeign,
        BackendError::DatasetDamaged,
        BackendError::PermissionDenied,
        BackendError::DiskFull,
        BackendError::NeedsReview,
        BackendError::ArithmeticOverflow,
        BackendError::UnknownCurrency,
        BackendError::CurrencyMismatch,
        BackendError::ConfirmationRequired,
        BackendError::PreOperationBackupFailed,
        BackendError::SyntheticRequired,
        BackendError::DatasetNotEmpty,
        BackendError::ArchiveRejected(ArchiveRejection::NotAnArchive),
        BackendError::DestinationRejected(PathRejection::Missing),
        BackendError::IdentityLocationRejected(PathRejection::Missing),
        BackendError::RecipientInvalid,
        BackendError::Cancelled,
    ];

    #[test]
    fn every_failure_has_a_distinct_bilingual_message() {
        let failures: Vec<Failure> = EVERY_BACKEND_ERROR
            .into_iter()
            .map(Failure::from)
            .chain([Failure::BackendUnavailable])
            .collect();
        for english in [false, true] {
            let messages: HashSet<&str> = failures.iter().map(|f| f.message(english)).collect();
            assert_eq!(messages.len(), failures.len(), "english: {english}");
            assert!(messages.iter().all(|message| !message.is_empty()));
        }
        for failure in failures {
            assert_ne!(failure.message(false), failure.message(true));
        }
    }
}
