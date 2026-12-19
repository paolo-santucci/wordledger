//! The ports of `files.rs`'s fake transaction that its use cases never reach,
//! and the few record reads they do. The including target declares
//! `unused_ports`, `FakeTx` and `FakeTx::data`, then expands the macro.

macro_rules! files_ports_impls {
    () => {
        const _: () = {
            use wl_application::{
                ChannelOwner, CrmTx, IdempotencyTx, PartyRef, PricingRef, PricingTx, QuoteTx,
                RatioRef, ReferenceTx, ServiceRef, SettingsTx, SpecialStatusRef, StatusOwner,
                StoredChannel, StoredClient, StoredContact, StoredConversion, StoredHistoryEntry,
                StoredIdempotency, StoredJob, StoredMembershipChange, StoredPrice, StoredPriceKey,
                StoredProject, StoredQuote, StoredQuoteItem, StoredService, StoredServiceGroup,
                StoredSettings, StoredSpecialStatus, StoredUnit, StoredUnitRatio, UnitRef, WorkTx,
                query::Keyset,
            };
            use wl_backend_api::{
                CatalogQuery, ClientId, ClientQuery, ContactId, ContactQuery, HistoryEntryId,
                HistoryQuery, IdempotencyKey, JobId, JobQuery, OperationId, PriceId, PriceQuery,
                ProjectId, ProjectQuery, QuoteId, QuoteQuery, Result, ServiceGroupId, ServiceId,
                ServiceQuery, SpecialStatusId, UnitId, UnitRatioId,
            };
            use wl_domain::{ChannelKind, RecordId};

            use wl_application::AuditActor;

            impl ReferenceTx for FakeTx {
                fn lineage_id(&mut self) -> Result<RecordId> {
                    Ok(RecordId::from_bytes([9; 16]))
                }
                fn party(&mut self, _: ClientId) -> Result<Option<PartyRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn contact_owner(&mut self, _: ContactId) -> Result<Option<(ClientId, bool)>> {
                    unreachable!("no use case under test reaches it")
                }
                fn project_owner(&mut self, _: ProjectId) -> Result<Option<(ClientId, String)>> {
                    unreachable!("no use case under test reaches it")
                }
                fn service_ref(&mut self, _: ServiceId) -> Result<Option<ServiceRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn unit_ref(&mut self, _: UnitId) -> Result<Option<UnitRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn ratio_ref(&mut self, _: UnitRatioId) -> Result<Option<RatioRef>> {
                    unreachable!("no use case under test reaches it")
                }
                fn special_status_ref(
                    &mut self,
                    _: SpecialStatusId,
                ) -> Result<Option<SpecialStatusRef>> {
                    unreachable!("no use case under test reaches it")
                }
            }

            impl CrmTx for FakeTx {
                fn client(&mut self, id: ClientId) -> Result<Option<StoredClient>> {
                    Ok(self.data.clients.iter().find(|row| row.id == id).cloned())
                }
                fn list_clients(
                    &mut self,
                    _: &ClientQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredClient>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_client(&mut self, _: &StoredClient) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_client(&mut self, _: &StoredClient) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn contact(&mut self, _: ContactId) -> Result<Option<StoredContact>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_contacts(
                    &mut self,
                    _: &ContactQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredContact>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_contact(&mut self, _: &StoredContact) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_contact(&mut self, _: &StoredContact) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn history_entry(
                    &mut self,
                    _: HistoryEntryId,
                ) -> Result<Option<StoredHistoryEntry>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_history(
                    &mut self,
                    _: &HistoryQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredHistoryEntry>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_history_entry(&mut self, _: &StoredHistoryEntry) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_history_entry(&mut self, _: &StoredHistoryEntry) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn channels(
                    &mut self,
                    _: ChannelOwner,
                    _: ChannelKind,
                ) -> Result<Vec<StoredChannel>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_channels(
                    &mut self,
                    _: ChannelOwner,
                    _: ChannelKind,
                    _: &[StoredChannel],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn categories(&mut self, _: ClientId) -> Result<Vec<String>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_categories(&mut self, _: ClientId, _: &[String]) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }

            impl WorkTx for FakeTx {
                fn project(&mut self, id: ProjectId) -> Result<Option<StoredProject>> {
                    Ok(self.data.projects.iter().find(|row| row.id == id).cloned())
                }
                fn list_projects(
                    &mut self,
                    _: &ProjectQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredProject>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_project(&mut self, _: &StoredProject) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_project(&mut self, _: &StoredProject) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn count_projects(&mut self) -> Result<u64> {
                    unreachable!("no use case under test reaches it")
                }
                fn job(&mut self, id: JobId) -> Result<Option<StoredJob>> {
                    Ok(self.data.jobs.iter().find(|row| row.id == id).cloned())
                }
                fn list_jobs(
                    &mut self,
                    _: &JobQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_jobs_sorted(
                    &mut self,
                    _: &JobQuery,
                    _: Option<&wl_application::query::ListAfter>,
                    _: u16,
                ) -> Result<wl_application::query::Listing<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_job(&mut self, _: &StoredJob) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_job(&mut self, _: &StoredJob) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn count_jobs(&mut self) -> Result<u64> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_membership_change(&mut self, _: &StoredMembershipChange) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn special_status(
                    &mut self,
                    _: SpecialStatusId,
                ) -> Result<Option<StoredSpecialStatus>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_special_statuses(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredSpecialStatus>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_special_status(&mut self, _: &StoredSpecialStatus) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_special_status(&mut self, _: &StoredSpecialStatus) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn special_statuses_of(&mut self, _: StatusOwner) -> Result<Vec<SpecialStatusId>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_special_statuses(
                    &mut self,
                    _: StatusOwner,
                    _: &[SpecialStatusId],
                ) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }

            impl IdempotencyTx for FakeTx {
                fn idempotency(
                    &mut self,
                    actor: AuditActor,
                    op: OperationId,
                    key: &IdempotencyKey,
                ) -> Result<Option<StoredIdempotency>> {
                    let mut rows = self.data.idempotency.iter();
                    Ok(rows
                        .find(|row| row.actor == actor && row.operation == op && row.key == *key)
                        .cloned())
                }
                fn insert_idempotency(&mut self, row: &StoredIdempotency) -> Result<()> {
                    self.data.idempotency.push(row.clone());
                    Ok(())
                }
            }

            impl PricingTx for FakeTx {
                fn service_group(
                    &mut self,
                    _: ServiceGroupId,
                ) -> Result<Option<StoredServiceGroup>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_service_groups(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredServiceGroup>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_service_group(&mut self, _: &StoredServiceGroup) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_service_group(&mut self, _: &StoredServiceGroup) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn group_ancestors(
                    &mut self,
                    _: ServiceGroupId,
                ) -> Result<Vec<StoredServiceGroup>> {
                    unreachable!("no use case under test reaches it")
                }
                fn service(&mut self, _: ServiceId) -> Result<Option<StoredService>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_services(
                    &mut self,
                    _: &ServiceQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredService>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_service(&mut self, _: &StoredService) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_service(&mut self, _: &StoredService) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn unit(&mut self, _: UnitId) -> Result<Option<StoredUnit>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_units(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredUnit>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_unit(&mut self, _: &StoredUnit) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_unit(&mut self, _: &StoredUnit) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn unit_ratio(&mut self, _: UnitRatioId) -> Result<Option<StoredUnitRatio>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_unit_ratios(
                    &mut self,
                    _: &CatalogQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredUnitRatio>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_unit_ratio(&mut self, _: &StoredUnitRatio) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_unit_ratio(&mut self, _: &StoredUnitRatio) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn active_ratio(
                    &mut self,
                    _: UnitId,
                    _: UnitId,
                ) -> Result<Option<StoredUnitRatio>> {
                    unreachable!("no use case under test reaches it")
                }
                fn price(&mut self, _: PriceId) -> Result<Option<StoredPrice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_prices(
                    &mut self,
                    _: &PriceQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredPrice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_price(&mut self, _: &StoredPrice) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_price(&mut self, _: &StoredPrice) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn active_price(&mut self, _: &StoredPriceKey) -> Result<Option<StoredPrice>> {
                    unreachable!("no use case under test reaches it")
                }
                fn open_items_referencing(&mut self, _: PricingRef) -> Result<u32> {
                    unreachable!("no use case under test reaches it")
                }
            }

            impl QuoteTx for FakeTx {
                fn quote(&mut self, _: QuoteId) -> Result<Option<StoredQuote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_quotes(
                    &mut self,
                    _: &QuoteQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredQuote>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_quote(&mut self, _: &StoredQuote) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_quote(&mut self, _: &StoredQuote) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn items(&mut self, _: QuoteId) -> Result<Vec<StoredQuoteItem>> {
                    unreachable!("no use case under test reaches it")
                }
                fn replace_items(&mut self, _: QuoteId, _: &[StoredQuoteItem]) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
                fn mark_converted(&mut self, _: QuoteId, _: &StoredConversion) -> Result<bool> {
                    unreachable!("no use case under test reaches it")
                }
                fn converted_jobs(&mut self, _: QuoteId) -> Result<Vec<JobId>> {
                    unreachable!("no use case under test reaches it")
                }
            }

            impl SettingsTx for FakeTx {
                fn business_settings(&mut self) -> Result<StoredSettings> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_business_settings(&mut self, _: &StoredSettings) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
        };

        const _: () = {
            use wl_application::documents::{
                FactsTx, IssueJournalTx, IssuerTx, RecordKey, RenditionTx, StoredFacts,
                StoredIssueJournal, StoredIssuer, StoredRendition,
            };
            use wl_application::query::Keyset;
            use wl_backend_api::{
                DocumentQuery, IdempotencyKey, RenditionId, Result, TemplateVersionId,
            };
            use wl_domain::RecordId;

            impl IssuerTx for FakeTx {
                fn issuer(&mut self) -> Result<Option<StoredIssuer>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn save_issuer(&mut self, _issuer: &StoredIssuer) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl FactsTx for FakeTx {
                fn facts(&mut self, _id: RecordId) -> Result<Option<StoredFacts>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn facts_of(&mut self, _record: RecordKey) -> Result<Option<StoredFacts>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_facts(&mut self, _facts: &StoredFacts) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl RenditionTx for FakeTx {
                fn rendition(&mut self, _id: RenditionId) -> Result<Option<StoredRendition>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn list_renditions(
                    &mut self,
                    _query: &DocumentQuery,
                    _after: Option<&Keyset>,
                    _limit: u16,
                ) -> Result<Vec<StoredRendition>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn original_of(&mut self, _record: RecordKey) -> Result<Option<StoredRendition>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn version_is_used(&mut self, _version: TemplateVersionId) -> Result<bool> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_rendition(&mut self, _rendition: &StoredRendition) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }

            impl IssueJournalTx for FakeTx {
                fn journal_by_key(
                    &mut self,
                    _key: &IdempotencyKey,
                ) -> Result<Option<StoredIssueJournal>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_journal(&mut self, _row: &StoredIssueJournal) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_journal(&mut self, _row: &StoredIssueJournal) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }
        };

        const _: () = {
            #[allow(unused_imports)]
            use wl_application::documents::{
                BlobRef, BlobTx, FactsTx, IssueJournalTx, IssuerTx, RecordKey, RenditionTx,
                StoredFacts, StoredIssueJournal, StoredIssuer, StoredRendition,
            };
            #[allow(unused_imports)]
            use wl_application::files::{
                FileEntryTx, FolderTx, FsOperationTx, IncidentResolution, IncidentTx,
                StoredFileEntry, StoredFileVersion, StoredFolderTemplate, StoredFsOperation,
                StoredFsStep, StoredIncident, StoredRecordFolder, StoredSubject,
            };
            #[allow(unused_imports)]
            use wl_application::query::Keyset;
            #[allow(unused_imports)]
            use wl_application::templates::{
                StoredDefault, StoredLegacySource, StoredTemplate, StoredTemplateFile,
                StoredTemplateVersion, TemplateTx,
            };
            #[allow(unused_imports)]
            use wl_backend_api::{
                DefaultScope, DocumentQuery, DocumentType, FileEntryId, FileQuery, FolderKind,
                FsOperationId, IdempotencyKey, IncidentId, IncidentQuery, LegacySourceId,
                RenditionId, Result, TemplateId, TemplateQuery, TemplateVersionId, VirtualPath,
            };
            #[allow(unused_imports)]
            use wl_domain::{RecordId, UtcTimestamp};

            impl TemplateTx for FakeTx {
                fn template(&mut self, _id: TemplateId) -> Result<Option<StoredTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn template_by_code(&mut self, _code: &str) -> Result<Option<StoredTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn list_templates(
                    &mut self,
                    _query: &TemplateQuery,
                    _after: Option<&Keyset>,
                    _limit: u16,
                ) -> Result<Vec<StoredTemplate>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_template(&mut self, _template: &StoredTemplate) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_template(&mut self, _template: &StoredTemplate) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn version(
                    &mut self,
                    _id: TemplateVersionId,
                ) -> Result<Option<StoredTemplateVersion>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn versions_of(
                    &mut self,
                    _template: TemplateId,
                ) -> Result<Vec<StoredTemplateVersion>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_version(
                    &mut self,
                    _version: &StoredTemplateVersion,
                    _files: &[StoredTemplateFile],
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn update_version(&mut self, _version: &StoredTemplateVersion) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn delete_draft(&mut self, _id: TemplateVersionId) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn version_files(
                    &mut self,
                    _id: TemplateVersionId,
                ) -> Result<Vec<StoredTemplateFile>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn put_version_file(
                    &mut self,
                    _draft: TemplateVersionId,
                    _file: &StoredTemplateFile,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn remove_version_file(
                    &mut self,
                    _draft: TemplateVersionId,
                    _path: &VirtualPath,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn default_for(
                    &mut self,
                    _scope: DefaultScope,
                    _doc_type: DocumentType,
                ) -> Result<Option<StoredDefault>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn save_default(&mut self, _default: &StoredDefault) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn delete_default(
                    &mut self,
                    _scope: DefaultScope,
                    _doc_type: DocumentType,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn legacy_source(
                    &mut self,
                    _id: LegacySourceId,
                ) -> Result<Option<StoredLegacySource>> {
                    unimplemented!("this fake keeps no documents")
                }
                fn insert_legacy_source(&mut self, _source: &StoredLegacySource) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
                fn set_legacy_mapping(
                    &mut self,
                    _id: LegacySourceId,
                    _template: TemplateId,
                ) -> Result<()> {
                    unimplemented!("this fake keeps no documents")
                }
            }
        };

        unused_finance_ports!(FakeTx);
    };
}
