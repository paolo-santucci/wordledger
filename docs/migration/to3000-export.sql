-- Export queries for the TO3000 5D import into WordLedger.
--
-- They only read. Run them on a restored copy of the TO30005D database, never
-- on the one in use. Run one query at a time and save its result as
-- <table>.csv, the name written above each query. The steps and the options of
-- SQL Server Management Studio are in to3000-to-wordledger.md.
--
-- Numbers and dates are converted to text here, so that the files do not
-- depend on the regional settings of the computer. Binary columns (images and
-- formatted text) and CLIENT_HASH are left out.

USE [TO30005D];
GO

-- ---------------------------------------------------------------------------
-- Checks before the export. Nothing to save.
-- ---------------------------------------------------------------------------

-- 1. The base currency. The import expects EUR.
SELECT c.[CURR_NAME] AS base_currency
FROM [dbo].[AIT$COMPANY] AS a
JOIN [dbo].[CURR] AS c ON c.[CURR_ID] = a.[CURR_ID];

-- 2. Invoice numbers used more than once for the same client. The import
--    refuses them, so this must return no rows. Different clients may have
--    the same number.
SELECT [CLIENT_ID], [CINV_FNUMB], COUNT(*) AS invoices
FROM [dbo].[CINVOICES]
WHERE [CINV_FNUMB] <> N''
GROUP BY [CLIENT_ID], [CINV_FNUMB]
HAVING COUNT(*) > 1;

-- 3. The quote statuses in use. The mapping sheet knows Unknown and needs a
--    meaning for any other.
SELECT [CQUO_STATUS], COUNT(*) AS quotes
FROM [dbo].[CMULTIQUOTES]
GROUP BY [CQUO_STATUS];

-- ---------------------------------------------------------------------------
-- Tables the import needs. Save all of them, the empty ones too.
-- ---------------------------------------------------------------------------

-- CLIENTS.csv
SELECT
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CLIENT_TYPE]) AS [CLIENT_TYPE],
    [CLIENT_NAME],
    [CLIENT_CODE],
    CONVERT(varchar(40), [CLIENT_PT_TYPE]) AS [CLIENT_PT_TYPE],
    CONVERT(varchar(40), [CLIENT_PT_DAYS]) AS [CLIENT_PT_DAYS],
    [CLIENT_STREET1],
    [CLIENT_STREET2],
    [CLIENT_CITY],
    [CLIENT_ZIP],
    [CLIENT_STATE],
    [CLIENT_GINFO],
    CONVERT(varchar(40), [COUN_ID]) AS [COUN_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    [CLIENT_WWW],
    [CLIENT_VATNUM],
    [CLIENT_APPINFO],
    [CLIENT_APPURL],
    [CLIENT_APPEMAIL],
    CONVERT(varchar(40), [CLIENT_NEXT_QUOTE]) AS [CLIENT_NEXT_QUOTE],
    CONVERT(varchar(40), [CLIENT_NEXT_JOB]) AS [CLIENT_NEXT_JOB],
    CONVERT(varchar(40), [CLIENT_NEXT_INVOICE]) AS [CLIENT_NEXT_INVOICE],
    CONVERT(varchar(40), [CLIENT_NEXT_PAYMENT]) AS [CLIENT_NEXT_PAYMENT],
    CONVERT(varchar(40), [CLIENT_NEXT_CN]) AS [CLIENT_NEXT_CN],
    CONVERT(varchar(40), [CLIENT_NEXT_REFUND]) AS [CLIENT_NEXT_REFUND],
    CONVERT(varchar(40), [CLIENT_MINFEE]) AS [CLIENT_MINFEE],
    [CLIENT_ADDONS],
    [CLIENT_PT_DESC],
    [CLIENT_EMAIL1],
    [CLIENT_EMAIL2],
    [CLIENT_PHONE1],
    [CLIENT_PHONE2],
    [CLIENT_PHONE3],
    [CLIENT_PHONE4],
    [CLIENT_FAX],
    CONVERT(varchar(19), [CLIENT_UPDATE_DATE], 120) AS [CLIENT_UPDATE_DATE],
    CONVERT(varchar(40), [CLIENT_UPDATE]) AS [CLIENT_UPDATE],
    CONVERT(varchar(40), [CLIENT_ADBSTATUS]) AS [CLIENT_ADBSTATUS],
    CONVERT(varchar(40), [CLIENT_INV_MINSUM]) AS [CLIENT_INV_MINSUM],
    CONVERT(varchar(40), [CLIENT_INV_PERIOD]) AS [CLIENT_INV_PERIOD],
    CONVERT(varchar(40), [CLIENT_FLAG]) AS [CLIENT_FLAG],
    CONVERT(varchar(40), [AIT$USER_ID]) AS [AIT$USER_ID],
    CONVERT(varchar(40), [TZI_ID]) AS [TZI_ID],
    [CLIENT_LINKEDIN],
    [CLIENT_FACEBOOK],
    [CLIENT_TWITTER],
    [CLIENT_CODICE],
    [CLIENT_PECDEST],
    [CLIENT_FISCALE],
    [XERO_CONTACT_ID],
    CONVERT(varchar(40), [CLIENT_FPA_CURR]) AS [CLIENT_FPA_CURR]
FROM [dbo].[CLIENTS];

-- CCONTACTS.csv
SELECT
    CONVERT(varchar(40), [CCON_ID]) AS [CCON_ID],
    [CCON_TITLE],
    [CCON_NAME],
    [CCON_EMAIL1],
    [CCON_EMAIL2],
    [CCON_PHONE1],
    [CCON_PHONE2],
    [CCON_FAX],
    [CCON_ADDONS],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    [CCON_SAL],
    [CCON_PHONE3],
    [CCON_PHONE4],
    CONVERT(varchar(40), [CCON_PARENT_ID]) AS [CCON_PARENT_ID],
    CONVERT(varchar(40), [CCON_ORDER]) AS [CCON_ORDER],
    CONVERT(varchar(40), [CCON_GROUP]) AS [CCON_GROUP],
    CONVERT(varchar(40), [CCON_DELETED]) AS [CCON_DELETED]
FROM [dbo].[CCONTACTS];

-- CPRICES.csv
SELECT
    CONVERT(varchar(40), [CPRC_ID]) AS [CPRC_ID],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [SERV_ID]) AS [SERV_ID],
    CONVERT(varchar(40), [UNIT_ID]) AS [UNIT_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    CONVERT(varchar(40), [PRICE]) AS [PRICE]
FROM [dbo].[CPRICES];

-- PROJECTS.csv
SELECT
    CONVERT(varchar(40), [PROJ_ID]) AS [PROJ_ID],
    CONVERT(varchar(40), [PROJ_NUMB]) AS [PROJ_NUMB],
    [PROJ_NAME],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [PROJ_PM]) AS [PROJ_PM],
    CONVERT(varchar(40), [PROJ_IS_STARTED]) AS [PROJ_IS_STARTED],
    CONVERT(varchar(40), [PROJ_IS_COMPLETED]) AS [PROJ_IS_COMPLETED],
    CONVERT(varchar(19), [PROJ_DEADLINE], 120) AS [PROJ_DEADLINE],
    CONVERT(varchar(19), [PROJ_COMPLETED], 120) AS [PROJ_COMPLETED],
    [PROJ_CODE],
    [PROJ_FULL],
    [PROJ_DESC],
    CONVERT(varchar(19), [PROJ_STARTED], 120) AS [PROJ_STARTED],
    CONVERT(varchar(40), [CLIENT_PM]) AS [CLIENT_PM],
    CONVERT(varchar(40), [PROJ_ADD_STATUS]) AS [PROJ_ADD_STATUS],
    CONVERT(varchar(40), [CLIENT_ACCOUNT]) AS [CLIENT_ACCOUNT],
    CONVERT(varchar(40), [PROJ_FLAG]) AS [PROJ_FLAG],
    CONVERT(varchar(40), [CQUO_ID]) AS [CQUO_ID],
    [JIRA_LINK]
FROM [dbo].[PROJECTS];

-- CJOBS.csv
SELECT
    CONVERT(varchar(40), [CJOB_ID]) AS [CJOB_ID],
    CONVERT(varchar(40), [CJOB_NUMB]) AS [CJOB_NUMB],
    [CJOB_CLCODE],
    [CJOB_NAME],
    CONVERT(varchar(19), [CJOB_DEADLINE], 120) AS [CJOB_DEADLINE],
    CONVERT(varchar(40), [CJOB_ISCOMPLETED]) AS [CJOB_ISCOMPLETED],
    CONVERT(varchar(19), [CJOB_COMPLETED], 120) AS [CJOB_COMPLETED],
    CONVERT(varchar(40), [CJOB_PRICE]) AS [CJOB_PRICE],
    CONVERT(varchar(40), [CJOB_VOLUME]) AS [CJOB_VOLUME],
    [CJOB_FEE_KIND],
    CONVERT(varchar(40), [CJOB_RATE]) AS [CJOB_RATE],
    CONVERT(varchar(40), [CJOB_TOTAL]) AS [CJOB_TOTAL],
    [CJOB_INSTRUCTION],
    [CJOB_WORKNOTES],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CCON_ID]) AS [CCON_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    CONVERT(varchar(40), [SERV_ID]) AS [SERV_ID],
    CONVERT(varchar(40), [UNIT_ID]) AS [UNIT_ID],
    CONVERT(varchar(40), [PROJ_ID]) AS [PROJ_ID],
    CONVERT(varchar(40), [CINV_ID]) AS [CINV_ID],
    [CJOB_PONUMB],
    [CJOB_COUNTNOTES],
    [CJOB_FNUMB],
    CONVERT(varchar(40), [CJOB_TOTAL_B]) AS [CJOB_TOTAL_B],
    CONVERT(varchar(19), [CJOB_ASSIGNED], 120) AS [CJOB_ASSIGNED],
    CONVERT(varchar(40), [CJOB_ADD_STATUS]) AS [CJOB_ADD_STATUS],
    CONVERT(varchar(40), [ES_MARK]) AS [ES_MARK]
FROM [dbo].[CJOBS];

-- CMULTIQUOTES.csv
SELECT
    CONVERT(varchar(40), [ID]) AS [ID],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CLIENT_PM]) AS [CLIENT_PM],
    CONVERT(varchar(40), [CQUO_PM]) AS [CQUO_PM],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    [CQUO_NAME],
    CONVERT(varchar(40), [CQUO_NUMB]) AS [CQUO_NUMB],
    [CQUO_FNUMB],
    CONVERT(varchar(10), [CQUO_SENT], 23) AS [CQUO_SENT],
    CONVERT(varchar(19), [CQUO_ASSIGNED], 120) AS [CQUO_ASSIGNED],
    CONVERT(varchar(19), [CQUO_DEADLINE], 120) AS [CQUO_DEADLINE],
    [CQUO_STATUS],
    [CQUO_REQU],
    [CQUO_ANSW],
    [CQUO_COUNTNOTES],
    CONVERT(varchar(40), [CQUO_RATE]) AS [CQUO_RATE],
    CONVERT(varchar(40), [CQUO_TOTAL]) AS [CQUO_TOTAL],
    CONVERT(varchar(40), [CQUO_TOTAL_B]) AS [CQUO_TOTAL_B],
    CONVERT(varchar(40), [CQUO_JOBS_TOTAL]) AS [CQUO_JOBS_TOTAL],
    CONVERT(varchar(40), [CQUO_JOBS_TOTAL_B]) AS [CQUO_JOBS_TOTAL_B],
    [CQUO_TAX1_TITLE],
    CONVERT(varchar(40), [CQUO_TAX1_VALUE]) AS [CQUO_TAX1_VALUE],
    CONVERT(varchar(40), [CQUO_TAX1_TOTAL]) AS [CQUO_TAX1_TOTAL],
    [CQUO_TAX2_TITLE],
    CONVERT(varchar(40), [CQUO_TAX2_VALUE]) AS [CQUO_TAX2_VALUE],
    CONVERT(varchar(40), [CQUO_TAX2_TOTAL]) AS [CQUO_TAX2_TOTAL],
    [CQUO_DIS1_TITLE],
    CONVERT(varchar(40), [CQUO_DIS1_VALUE]) AS [CQUO_DIS1_VALUE],
    CONVERT(varchar(40), [CQUO_DIS1_TOTAL]) AS [CQUO_DIS1_TOTAL],
    [CQUO_DIS2_TITLE],
    CONVERT(varchar(40), [CQUO_DIS2_VALUE]) AS [CQUO_DIS2_VALUE],
    CONVERT(varchar(40), [CQUO_DIS2_TOTAL]) AS [CQUO_DIS2_TOTAL],
    CONVERT(varchar(40), [CQUO_TAX1_TOTAL_B]) AS [CQUO_TAX1_TOTAL_B],
    CONVERT(varchar(40), [CQUO_TAX2_TOTAL_B]) AS [CQUO_TAX2_TOTAL_B],
    CONVERT(varchar(40), [CQUO_DIS1_TOTAL_B]) AS [CQUO_DIS1_TOTAL_B],
    CONVERT(varchar(40), [CQUO_DIS2_TOTAL_B]) AS [CQUO_DIS2_TOTAL_B],
    CONVERT(varchar(40), [CQUO_SUB_TOTAL]) AS [CQUO_SUB_TOTAL],
    CONVERT(varchar(40), [CQUO_SUB_TOTAL_B]) AS [CQUO_SUB_TOTAL_B],
    CONVERT(varchar(40), [CQUO_VOLUME_B]) AS [CQUO_VOLUME_B]
FROM [dbo].[CMULTIQUOTES];

-- CMULTIQUOTEITEMS.csv
SELECT
    CONVERT(varchar(40), [ID]) AS [ID],
    CONVERT(varchar(40), [CQUO_ID]) AS [CQUO_ID],
    CONVERT(varchar(40), [SERV_ID]) AS [SERV_ID],
    CONVERT(varchar(40), [UNIT_ID]) AS [UNIT_ID],
    [QI_NAME],
    CONVERT(varchar(40), [QI_PRICE]) AS [QI_PRICE],
    CONVERT(varchar(40), [QI_VOLUME]) AS [QI_VOLUME],
    [QI_FEE_KIND],
    CONVERT(varchar(40), [QI_TOTAL]) AS [QI_TOTAL],
    [QI_COUNTNOTES]
FROM [dbo].[CMULTIQUOTEITEMS];

-- CINVOICES.csv
SELECT
    CONVERT(varchar(40), [CINV_ID]) AS [CINV_ID],
    CONVERT(varchar(10), [CINV_DATE], 23) AS [CINV_DATE],
    CONVERT(varchar(40), [CINV_NUMB]) AS [CINV_NUMB],
    CONVERT(varchar(40), [CINV_GNUMB]) AS [CINV_GNUMB],
    CONVERT(varchar(40), [CINV_JOBS_TOTAL]) AS [CINV_JOBS_TOTAL],
    [CINV_TAX1_TITLE],
    CONVERT(varchar(40), [CINV_TAX1_VALUE]) AS [CINV_TAX1_VALUE],
    [CINV_TAX2_TITLE],
    CONVERT(varchar(40), [CINV_TAX2_VALUE]) AS [CINV_TAX2_VALUE],
    [CINV_DIS1_TITLE],
    CONVERT(varchar(40), [CINV_DIS1_VALUE]) AS [CINV_DIS1_VALUE],
    [CINV_DIS2_TITLE],
    CONVERT(varchar(40), [CINV_DIS2_VALUE]) AS [CINV_DIS2_VALUE],
    CONVERT(varchar(40), [CINV_TAX1_TOTAL]) AS [CINV_TAX1_TOTAL],
    CONVERT(varchar(40), [CINV_TAX2_TOTAL]) AS [CINV_TAX2_TOTAL],
    CONVERT(varchar(40), [CINV_DIS1_TOTAL]) AS [CINV_DIS1_TOTAL],
    CONVERT(varchar(40), [CINV_DIS2_TOTAL]) AS [CINV_DIS2_TOTAL],
    CONVERT(varchar(40), [CINV_TOTAL]) AS [CINV_TOTAL],
    CONVERT(varchar(40), [CINV_RATE]) AS [CINV_RATE],
    CONVERT(varchar(40), [CINV_ASSIGN_TOTAL]) AS [CINV_ASSIGN_TOTAL],
    CONVERT(varchar(40), [CINV_ADJUST_TOTAL]) AS [CINV_ADJUST_TOTAL],
    CONVERT(varchar(10), [CINV_ADJUST_DATE], 23) AS [CINV_ADJUST_DATE],
    [CINV_ADJUST_DESC],
    CONVERT(varchar(10), [CINV_FACT_SETTL_DATE], 23) AS [CINV_FACT_SETTL_DATE],
    CONVERT(varchar(10), [CINV_PLAN_SETTL_DATE], 23) AS [CINV_PLAN_SETTL_DATE],
    [CINV_NOTES],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    CONVERT(varchar(40), [CINV_IS_VOID]) AS [CINV_IS_VOID],
    [CINV_VOID_DESC],
    [CINV_VOID_NOTE],
    [CINV_FNUMB],
    CONVERT(varchar(40), [CINV_TAX1_TOTAL_B]) AS [CINV_TAX1_TOTAL_B],
    CONVERT(varchar(40), [CINV_TAX2_TOTAL_B]) AS [CINV_TAX2_TOTAL_B],
    CONVERT(varchar(40), [CINV_DIS1_TOTAL_B]) AS [CINV_DIS1_TOTAL_B],
    CONVERT(varchar(40), [CINV_DIS2_TOTAL_B]) AS [CINV_DIS2_TOTAL_B],
    CONVERT(varchar(40), [CINV_TOTAL_B]) AS [CINV_TOTAL_B],
    CONVERT(varchar(40), [CINV_ASSIGN_TOTAL_B]) AS [CINV_ASSIGN_TOTAL_B],
    CONVERT(varchar(40), [CINV_ADJUST_TOTAL_B]) AS [CINV_ADJUST_TOTAL_B],
    CONVERT(varchar(10), [CINV_VOID_DATE], 23) AS [CINV_VOID_DATE],
    CONVERT(varchar(40), [CCON_ID]) AS [CCON_ID],
    CONVERT(varchar(40), [CINV_IS_FINAL]) AS [CINV_IS_FINAL],
    CONVERT(varchar(40), [PM_ID]) AS [PM_ID],
    CONVERT(varchar(40), [CINV_COPY]) AS [CINV_COPY],
    CONVERT(varchar(40), [CINV_EXP_VALUE]) AS [CINV_EXP_VALUE],
    [CINV_EXP_DESC],
    CONVERT(varchar(40), [CINV_CN_TOTAL]) AS [CINV_CN_TOTAL],
    CONVERT(varchar(40), [CINV_CN_TOTAL_B]) AS [CINV_CN_TOTAL_B],
    CONVERT(varchar(40), [CINV_FATTURAPA_CODE]) AS [CINV_FATTURAPA_CODE],
    CONVERT(varchar(40), [CINV_VOLUME_B]) AS [CINV_VOLUME_B]
FROM [dbo].[CINVOICES];

-- CPAYMENTS.csv
SELECT
    CONVERT(varchar(40), [CPAYM_ID]) AS [CPAYM_ID],
    CONVERT(varchar(40), [CPAYM_NUMB]) AS [CPAYM_NUMB],
    CONVERT(varchar(10), [CPAYM_DATE], 23) AS [CPAYM_DATE],
    CONVERT(varchar(40), [CPAYM_TOTAL]) AS [CPAYM_TOTAL],
    CONVERT(varchar(40), [CPAYM_RATE]) AS [CPAYM_RATE],
    CONVERT(varchar(40), [CPAYM_ASSIGN_TOTAL]) AS [CPAYM_ASSIGN_TOTAL],
    CONVERT(varchar(40), [CPAYM_ADJUST_TOTAL]) AS [CPAYM_ADJUST_TOTAL],
    CONVERT(varchar(10), [CPAYM_ADJUST_DATE], 23) AS [CPAYM_ADJUST_DATE],
    [CPAYM_ADJUST_DESC],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    [CPAYM_FNUMB],
    CONVERT(varchar(40), [CPAYM_TOTAL_B]) AS [CPAYM_TOTAL_B],
    CONVERT(varchar(40), [CPAYM_ASSIGN_TOTAL_B]) AS [CPAYM_ASSIGN_TOTAL_B],
    CONVERT(varchar(40), [CPAYM_ADJUST_TOTAL_B]) AS [CPAYM_ADJUST_TOTAL_B],
    [CPAYM_DESC]
FROM [dbo].[CPAYMENTS];

-- CFINLINKS.csv
SELECT
    CONVERT(varchar(40), [CINV_ID]) AS [CINV_ID],
    CONVERT(varchar(40), [CPAYM_ID]) AS [CPAYM_ID],
    CONVERT(varchar(40), [LINK_SUM]) AS [LINK_SUM]
FROM [dbo].[CFINLINKS];

-- CURR.csv
SELECT
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    [CURR_NAME],
    [CURR_DESC]
FROM [dbo].[CURR];

-- COUNTRIES.csv
SELECT
    CONVERT(varchar(40), [COUN_ID]) AS [COUN_ID],
    [COUN_NAME],
    CONVERT(varchar(40), [TZI_ID]) AS [TZI_ID],
    [COUN_CODE]
FROM [dbo].[COUNTRIES];

-- SERVICES.csv
SELECT
    CONVERT(varchar(40), [SERV_ID]) AS [SERV_ID],
    [SERV_NAME],
    CONVERT(varchar(40), [SERV_PARENT_ID]) AS [SERV_PARENT_ID],
    CONVERT(varchar(40), [SERV_NOTAVAIL]) AS [SERV_NOTAVAIL],
    CONVERT(varchar(40), [ERNK_ID]) AS [ERNK_ID],
    CONVERT(varchar(40), [LANG_SOUR_ID]) AS [LANG_SOUR_ID],
    CONVERT(varchar(40), [LANG_TARG_ID]) AS [LANG_TARG_ID]
FROM [dbo].[SERVICES];

-- UNITS.csv
SELECT
    CONVERT(varchar(40), [UNIT_ID]) AS [UNIT_ID],
    [UNIT_NAME],
    CONVERT(varchar(40), [UNIT_ANYCOUNT]) AS [UNIT_ANYCOUNT],
    CONVERT(varchar(40), [UNIT_TYPE]) AS [UNIT_TYPE],
    CONVERT(varchar(40), [UNIT_VALUE]) AS [UNIT_VALUE],
    CONVERT(varchar(40), [UNIT_EXACTSPENT]) AS [UNIT_EXACTSPENT]
FROM [dbo].[UNITS];

-- ---------------------------------------------------------------------------
-- Tables kept unchanged. Optional: export the ones you want WordLedger to keep.
-- ---------------------------------------------------------------------------

-- UNITRATIOS.csv
SELECT
    CONVERT(varchar(40), [SRC_UNIT_ID]) AS [SRC_UNIT_ID],
    CONVERT(varchar(40), [DEST_UNIT_ID]) AS [DEST_UNIT_ID],
    CONVERT(varchar(40), [RATIO]) AS [RATIO]
FROM [dbo].[UNITRATIOS];

-- EXCHRATES.csv
SELECT
    CONVERT(varchar(40), [EXCH_SRC_CURR]) AS [EXCH_SRC_CURR],
    CONVERT(varchar(40), [EXCH_DST_CURR]) AS [EXCH_DST_CURR],
    CONVERT(varchar(40), [EXCH_RATE]) AS [EXCH_RATE]
FROM [dbo].[EXCHRATES];

-- CN.csv
SELECT
    CONVERT(varchar(40), [CN_ID]) AS [CN_ID],
    CONVERT(varchar(10), [CN_DATE], 23) AS [CN_DATE],
    CONVERT(varchar(40), [CN_NUMB]) AS [CN_NUMB],
    [CN_FNUMB],
    CONVERT(varchar(40), [CINV_ID]) AS [CINV_ID],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CCON_ID]) AS [CCON_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    CONVERT(varchar(40), [CN_RATE]) AS [CN_RATE],
    CONVERT(varchar(40), [CN_SUB_TOTAL]) AS [CN_SUB_TOTAL],
    [CN_TAX1_TITLE],
    CONVERT(varchar(40), [CN_TAX1_VALUE]) AS [CN_TAX1_VALUE],
    CONVERT(varchar(40), [CN_TAX1_TOTAL]) AS [CN_TAX1_TOTAL],
    [CN_TAX2_TITLE],
    CONVERT(varchar(40), [CN_TAX2_VALUE]) AS [CN_TAX2_VALUE],
    CONVERT(varchar(40), [CN_TAX2_TOTAL]) AS [CN_TAX2_TOTAL],
    CONVERT(varchar(40), [CN_TOTAL]) AS [CN_TOTAL],
    CONVERT(varchar(40), [CN_ASSIGN_TOTAL]) AS [CN_ASSIGN_TOTAL],
    [CN_NOTES],
    CONVERT(varchar(40), [CN_STATUS]) AS [CN_STATUS],
    CONVERT(varchar(40), [CN_SUB_TOTAL_B]) AS [CN_SUB_TOTAL_B],
    CONVERT(varchar(40), [CN_TAX1_TOTAL_B]) AS [CN_TAX1_TOTAL_B],
    CONVERT(varchar(40), [CN_TAX2_TOTAL_B]) AS [CN_TAX2_TOTAL_B],
    CONVERT(varchar(40), [CN_TOTAL_B]) AS [CN_TOTAL_B],
    CONVERT(varchar(40), [CN_ASSIGN_TOTAL_B]) AS [CN_ASSIGN_TOTAL_B]
FROM [dbo].[CN];

-- CREFUNDS.csv
SELECT
    CONVERT(varchar(40), [CREF_ID]) AS [CREF_ID],
    CONVERT(varchar(40), [CREF_NUMB]) AS [CREF_NUMB],
    CONVERT(varchar(10), [CREF_DATE], 23) AS [CREF_DATE],
    CONVERT(varchar(40), [CREF_TOTAL]) AS [CREF_TOTAL],
    CONVERT(varchar(40), [CREF_RATE]) AS [CREF_RATE],
    CONVERT(varchar(40), [CREF_ASSIGN_TOTAL]) AS [CREF_ASSIGN_TOTAL],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    [CREF_FNUMB],
    [CREF_DESC],
    CONVERT(varchar(40), [CREF_TOTAL_B]) AS [CREF_TOTAL_B],
    CONVERT(varchar(40), [CREF_ASSIGN_TOTAL_B]) AS [CREF_ASSIGN_TOTAL_B]
FROM [dbo].[CREFUNDS];

-- CN_FINLINKS.csv
SELECT
    CONVERT(varchar(40), [CN_ID]) AS [CN_ID],
    CONVERT(varchar(40), [CREF_ID]) AS [CREF_ID],
    CONVERT(varchar(40), [LINK_SUM]) AS [LINK_SUM]
FROM [dbo].[CN_FINLINKS];

-- TAXES.csv
SELECT
    CONVERT(varchar(40), [TAX_ID]) AS [TAX_ID],
    [TAX_NAME],
    CONVERT(varchar(40), [TAX_VALUE]) AS [TAX_VALUE]
FROM [dbo].[TAXES];

-- DISCOUNTS.csv
SELECT
    CONVERT(varchar(40), [DISC_ID]) AS [DISC_ID],
    [DISC_NAME],
    CONVERT(varchar(40), [DISC_VALUE]) AS [DISC_VALUE]
FROM [dbo].[DISCOUNTS];

-- CTAXDEFS.csv
SELECT
    CONVERT(varchar(40), [CTAX_ID]) AS [CTAX_ID],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CTAX_T1]) AS [CTAX_T1],
    CONVERT(varchar(40), [CTAX_T2]) AS [CTAX_T2]
FROM [dbo].[CTAXDEFS];

-- CDISCOUNTDEFS.csv
SELECT
    CONVERT(varchar(40), [CDIS_ID]) AS [CDIS_ID],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CDIS_D1]) AS [CDIS_D1],
    CONVERT(varchar(40), [CDIS_D2]) AS [CDIS_D2]
FROM [dbo].[CDISCOUNTDEFS];

-- CACCOUNTS.csv
SELECT
    CONVERT(varchar(40), [CACC_ID]) AS [CACC_ID],
    [CACC_NAME],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [CCON_ID]) AS [CCON_ID]
FROM [dbo].[CACCOUNTS];

-- CINFO.csv
SELECT
    CONVERT(varchar(40), [CINF_ID]) AS [CINF_ID],
    [CINF_SUBJ],
    [CINF_BODY],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    CONVERT(varchar(40), [INFSTAT_ID]) AS [INFSTAT_ID]
FROM [dbo].[CINFO];

-- PINFO.csv
SELECT
    CONVERT(varchar(40), [PINF_ID]) AS [PINF_ID],
    [PINF_SUBJ],
    CONVERT(varchar(40), [PROJ_ID]) AS [PROJ_ID],
    [PINF_BODY],
    CONVERT(varchar(40), [INFSTAT_ID]) AS [INFSTAT_ID]
FROM [dbo].[PINFO];

-- CTRACK.csv
SELECT
    CONVERT(varchar(40), [CTRACK_ID]) AS [CTRACK_ID],
    CONVERT(varchar(10), [CTRACK_DATE], 23) AS [CTRACK_DATE],
    [CTRACK_INFO],
    CONVERT(varchar(40), [CLIENT_ID]) AS [CLIENT_ID],
    [CTRACK_MEMO]
FROM [dbo].[CTRACK];

-- LANGS_ALL.csv
SELECT
    CONVERT(varchar(40), [LANG_ID]) AS [LANG_ID],
    [LANG_CODE],
    [LANG_NAME],
    [LANG_CODE_T]
FROM [dbo].[LANGS_ALL];

-- PMETHODS.csv
SELECT
    CONVERT(varchar(40), [PM_ID]) AS [PM_ID],
    [PM_NAME],
    [PM_BODY]
FROM [dbo].[PMETHODS];

-- TASKS.csv
SELECT
    CONVERT(varchar(40), [TASK_ID]) AS [TASK_ID],
    CONVERT(varchar(40), [PROJ_ID]) AS [PROJ_ID],
    CONVERT(varchar(40), [TASK_CODE_ID]) AS [TASK_CODE_ID],
    CONVERT(varchar(40), [LANG_SOUR_ID]) AS [LANG_SOUR_ID],
    CONVERT(varchar(40), [LANG_TARG_ID]) AS [LANG_TARG_ID],
    [DETAILS],
    [FILES],
    CONVERT(varchar(40), [ROLE_ID]) AS [ROLE_ID],
    CONVERT(varchar(40), [EXEC_ID]) AS [EXEC_ID],
    CONVERT(varchar(19), [DEADLINE], 120) AS [DEADLINE],
    CONVERT(varchar(40), [COMPLETED]) AS [COMPLETED]
FROM [dbo].[TASKS];

-- KB.csv
SELECT
    CONVERT(varchar(40), [KB_ID]) AS [KB_ID],
    [KB_SUBJ],
    CONVERT(varchar(40), [KB_TYPE]) AS [KB_TYPE],
    CONVERT(varchar(40), [KB_PARENT_ID]) AS [KB_PARENT_ID],
    CONVERT(varchar(40), [KB_POS]) AS [KB_POS]
FROM [dbo].[KB];

-- AIT$COMPANY.csv
SELECT
    CONVERT(varchar(40), [COMP_ID]) AS [COMP_ID],
    [COMP_NAME],
    CONVERT(varchar(40), [COMP_PT_TYPE]) AS [COMP_PT_TYPE],
    CONVERT(varchar(40), [COMP_PT_DAYS]) AS [COMP_PT_DAYS],
    [COMP_PT_DESC],
    CONVERT(varchar(40), [COMP_PT_MINFEE]) AS [COMP_PT_MINFEE],
    CONVERT(varchar(40), [CURR_ID]) AS [CURR_ID],
    CONVERT(varchar(40), [AUTO_INVC_DETAILS]) AS [AUTO_INVC_DETAILS],
    CONVERT(varchar(40), [CLNT_NAME_SYSTEM]) AS [CLNT_NAME_SYSTEM],
    CONVERT(varchar(40), [RESO_NAME_SYSTEM]) AS [RESO_NAME_SYSTEM],
    [COMP_ROOTFOLDER],
    CONVERT(varchar(40), [COMP_FOLDERPRJNAME]) AS [COMP_FOLDERPRJNAME],
    CONVERT(varchar(40), [COMP_FOLDERCLNTNAME]) AS [COMP_FOLDERCLNTNAME],
    CONVERT(varchar(40), [COMP_NEXT_INVOICE]) AS [COMP_NEXT_INVOICE],
    CONVERT(varchar(40), [COMP_NEXT_PO]) AS [COMP_NEXT_PO],
    CONVERT(varchar(40), [COMP_NEXT_PROJECT]) AS [COMP_NEXT_PROJECT],
    [STR_S1],
    CONVERT(varchar(19), [STR_S2], 120) AS [STR_S2],
    CONVERT(varchar(40), [STR_S3]) AS [STR_S3],
    CONVERT(varchar(40), [COMP_CATCOUNTENABLE]) AS [COMP_CATCOUNTENABLE],
    CONVERT(varchar(40), [UNIT_ID]) AS [UNIT_ID],
    CONVERT(varchar(40), [COMP_PT_FROM]) AS [COMP_PT_FROM],
    CONVERT(varchar(40), [ANNUALGCODING]) AS [ANNUALGCODING],
    [ANNUALTEMPLATE],
    [COMP_CLFOLDERS],
    [COMP_PROJFOLDERS],
    [COMP_EXPFOLDERS],
    [COMP_JAFOLDERS],
    [COMP_FRFOLDERS],
    [COMP_POFOLDERS],
    CONVERT(varchar(40), [ALERT_WS]) AS [ALERT_WS],
    [COMP_ADDR_FMT],
    CONVERT(varchar(40), [CANDELETEMIDDLEINV]) AS [CANDELETEMIDDLEINV],
    [LAST_PAYMENT_METHOD],
    CONVERT(varchar(40), [CL_INV_COPY]) AS [CL_INV_COPY],
    CONVERT(varchar(19), [CODE_CHANGE_DATE], 120) AS [CODE_CHANGE_DATE],
    CONVERT(varchar(40), [ALLOW_MAUC]) AS [ALLOW_MAUC],
    [COMP_LOCALFOLDER],
    CONVERT(varchar(40), [APPR_CORP_JOBS]) AS [APPR_CORP_JOBS],
    CONVERT(varchar(40), [APPR_FREE_JOBS]) AS [APPR_FREE_JOBS],
    CONVERT(varchar(40), [SHOW_ONLY_ENABLED_USERS]) AS [SHOW_ONLY_ENABLED_USERS],
    CONVERT(varchar(40), [DB_NOTIF_INTERVAL]) AS [DB_NOTIF_INTERVAL],
    CONVERT(varchar(40), [BASE_UNIT_ID]) AS [BASE_UNIT_ID],
    CONVERT(varchar(40), [COMP_INV_LIMIT_MONTH]) AS [COMP_INV_LIMIT_MONTH],
    CONVERT(varchar(40), [COMP_INV_LIMIT_DAY]) AS [COMP_INV_LIMIT_DAY],
    CONVERT(varchar(40), [JIRA_ENABLE]) AS [JIRA_ENABLE],
    [JIRA_SERVER],
    [JIRA_REST_API_PATH],
    CONVERT(varchar(40), [BROADCAST_ID]) AS [BROADCAST_ID],
    CONVERT(varchar(40), [BROADCAST_SEND]) AS [BROADCAST_SEND],
    [BROADCAST_MSG],
    [BROADCAST_LINK],
    CONVERT(varchar(40), [BROADCAST_AH]) AS [BROADCAST_AH],
    CONVERT(varchar(19), [BROADCAST_AHDATE], 120) AS [BROADCAST_AHDATE],
    CONVERT(varchar(40), [BROADCAST_UPDATE]) AS [BROADCAST_UPDATE],
    CONVERT(varchar(40), [BSTAR_EACH]) AS [BSTAR_EACH],
    CONVERT(varchar(40), [SSTAR_EACH]) AS [SSTAR_EACH],
    CONVERT(varchar(40), [USE_LOCK_RECORDS]) AS [USE_LOCK_RECORDS],
    CONVERT(varchar(40), [AUTO_RATES]) AS [AUTO_RATES],
    CONVERT(varchar(40), [AUTO_RATES_DAYS]) AS [AUTO_RATES_DAYS],
    CONVERT(varchar(10), [AUTO_RATES_LAST], 23) AS [AUTO_RATES_LAST],
    CONVERT(varchar(10), [AUTO_RATES_NEXT], 23) AS [AUTO_RATES_NEXT],
    CONVERT(varchar(40), [EXACTSPENT_FEEDBACK]) AS [EXACTSPENT_FEEDBACK],
    CONVERT(varchar(40), [REMOVE_RTF_PICS]) AS [REMOVE_RTF_PICS]
FROM [dbo].[AIT$COMPANY];

-- AIT$QUERIES.csv
SELECT
    CONVERT(varchar(40), [Q_ID]) AS [Q_ID],
    [Q_NAME],
    [Q_DESC],
    [Q_SQL],
    [Q_SRC]
FROM [dbo].[AIT$QUERIES];
