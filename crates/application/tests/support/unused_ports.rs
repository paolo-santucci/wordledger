//! The business ports of a fake transaction whose use cases never reach them.

macro_rules! unused_ports {
    ($tx:ty) => {
        const _: () = {
            use wl_application::{
                AuditActor, ChannelOwner, CrmTx, IdempotencyTx, PartyRef, PricingRef, PricingTx,
                QuoteTx, RatioRef, ReferenceTx, ServiceRef, SettingsTx, SpecialStatusRef,
                StatusOwner, StoredChannel, StoredClient, StoredContact, StoredConversion,
                StoredHistoryEntry, StoredIdempotency, StoredJob, StoredMembershipChange,
                StoredPrice, StoredPriceKey, StoredProject, StoredQuote, StoredQuoteItem,
                StoredService, StoredServiceGroup, StoredSettings, StoredSpecialStatus, StoredUnit,
                StoredUnitRatio, UnitRef, WorkTx, query::Keyset,
            };
            use wl_backend_api::{
                CatalogQuery, ClientId, ClientQuery, ContactId, ContactQuery, HistoryEntryId,
                HistoryQuery, IdempotencyKey, JobId, JobQuery, OperationId, PriceId, PriceQuery,
                ProjectId, ProjectQuery, QuoteId, QuoteQuery, Result, ServiceGroupId, ServiceId,
                ServiceQuery, SpecialStatusId, UnitId, UnitRatioId,
            };
            use wl_domain::{ChannelKind, RecordId};

            impl ReferenceTx for $tx {
                fn lineage_id(&mut self) -> Result<RecordId> {
                    unreachable!("no use case under test reaches it")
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
            impl CrmTx for $tx {
                fn client(&mut self, _: ClientId) -> Result<Option<StoredClient>> {
                    unreachable!("no use case under test reaches it")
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
            impl PricingTx for $tx {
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
            impl WorkTx for $tx {
                fn project(&mut self, _: ProjectId) -> Result<Option<StoredProject>> {
                    unreachable!("no use case under test reaches it")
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
                fn job(&mut self, _: JobId) -> Result<Option<StoredJob>> {
                    unreachable!("no use case under test reaches it")
                }
                fn list_jobs(
                    &mut self,
                    _: &JobQuery,
                    _: Option<&Keyset>,
                    _: u16,
                ) -> Result<Vec<StoredJob>> {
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
            impl QuoteTx for $tx {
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
            impl SettingsTx for $tx {
                fn business_settings(&mut self) -> Result<StoredSettings> {
                    unreachable!("no use case under test reaches it")
                }
                fn update_business_settings(&mut self, _: &StoredSettings) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
            impl IdempotencyTx for $tx {
                fn idempotency(
                    &mut self,
                    _: AuditActor,
                    _: OperationId,
                    _: &IdempotencyKey,
                ) -> Result<Option<StoredIdempotency>> {
                    unreachable!("no use case under test reaches it")
                }
                fn insert_idempotency(&mut self, _: &StoredIdempotency) -> Result<()> {
                    unreachable!("no use case under test reaches it")
                }
            }
        };
    };
}
