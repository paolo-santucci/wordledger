//! The single issuer row.

use rusqlite::params;
use wl_application::documents::{IssuerTx, StoredIssuer};
use wl_backend_api::Result;

use crate::{SqliteBusinessTx, repo::row::column};

impl IssuerTx for SqliteBusinessTx<'_> {
    fn issuer(&mut self) -> Result<Option<StoredIssuer>> {
        self.fetch_one(
            "SELECT legal_name, address, country, vat_id, tax_code, email, phone,
                payment_details, logo_sha256, revision FROM doc_issuer WHERE id=1",
            [],
            |row| {
                Ok(StoredIssuer {
                    legal_name: column(row, 0)?,
                    address: column(row, 1)?,
                    country: column(row, 2)?,
                    vat_id: column(row, 3)?,
                    tax_code: column(row, 4)?,
                    email: column(row, 5)?,
                    phone: column(row, 6)?,
                    payment_details: column(row, 7)?,
                    logo_sha256: column(row, 8)?,
                    revision: column(row, 9)?,
                })
            },
        )
    }

    fn save_issuer(&mut self, issuer: &StoredIssuer) -> Result<()> {
        self.exec(
            "INSERT INTO doc_issuer(id, legal_name, address, country, vat_id, tax_code, email,
                    phone, payment_details, logo_sha256, revision)
                VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                ON CONFLICT(id) DO UPDATE SET legal_name=excluded.legal_name,
                    address=excluded.address, country=excluded.country, vat_id=excluded.vat_id,
                    tax_code=excluded.tax_code, email=excluded.email, phone=excluded.phone,
                    payment_details=excluded.payment_details, logo_sha256=excluded.logo_sha256,
                    revision=excluded.revision",
            params![
                issuer.legal_name,
                issuer.address,
                issuer.country,
                issuer.vat_id,
                issuer.tax_code,
                issuer.email,
                issuer.phone,
                issuer.payment_details,
                issuer.logo_sha256,
                issuer.revision,
            ],
        )?;
        Ok(())
    }
}
