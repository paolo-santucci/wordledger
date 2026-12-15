# Template variables

Generated from `wl_backend_api::snapshot`; do not edit.

## price_list.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | yes | The client; `null` for the general price list. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `prices` | list | no | Prices. |
| `prices[].service` | text | no | Service name. |
| `prices[].unit` | text | no | Unit name. |
| `prices[].unit_price` | object | no | Price per unit. |
| `prices[].unit_price.amount` | decimal | no | Canonical decimal amount. |
| `prices[].unit_price.currency` | text | no | ISO 4217 code. |
| `prices[].unit_price.display` | text | no | The amount as printed. |
| `notes` | text | yes | Notes. |

## quotation.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client or prospect. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `title` | text | yes | Title of the quote. |
| `lines` | list | no | Quoted items. |
| `lines[].position` | integer | no | Position from 1. |
| `lines[].description` | text | no | What was delivered. |
| `lines[].quantity` | decimal | yes | Quantity. |
| `lines[].unit` | text | yes | Unit name. |
| `lines[].rate` | decimal | yes | Price per unit. |
| `lines[].amount` | object | no | Line total. |
| `lines[].amount.amount` | decimal | no | Canonical decimal amount. |
| `lines[].amount.currency` | text | no | ISO 4217 code. |
| `lines[].amount.display` | text | no | The amount as printed. |
| `components` | list | no | Discounts, surcharges and taxes. |
| `components[].kind` | text | no | Stable component code. |
| `components[].label` | text | no | Printed label. |
| `components[].percent` | decimal | yes | Percentage, when the component is one. |
| `components[].amount` | object | no | Signed amount. |
| `components[].amount.amount` | decimal | no | Canonical decimal amount. |
| `components[].amount.currency` | text | no | ISO 4217 code. |
| `components[].amount.display` | text | no | The amount as printed. |
| `totals` | object | no | Totals. |
| `totals.net` | object | no | Total before taxes. |
| `totals.net.amount` | decimal | no | Canonical decimal amount. |
| `totals.net.currency` | text | no | ISO 4217 code. |
| `totals.net.display` | text | no | The amount as printed. |
| `totals.tax_total` | object | no | Sum of the taxes. |
| `totals.tax_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.tax_total.currency` | text | no | ISO 4217 code. |
| `totals.tax_total.display` | text | no | The amount as printed. |
| `totals.total` | object | no | Total to pay. |
| `totals.total.amount` | decimal | no | Canonical decimal amount. |
| `totals.total.currency` | text | no | ISO 4217 code. |
| `totals.total.display` | text | no | The amount as printed. |
| `totals.base_total` | object | yes | Total in the base currency, for a foreign-currency document. |
| `totals.base_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.base_total.currency` | text | no | ISO 4217 code. |
| `totals.base_total.display` | text | no | The amount as printed. |
| `notes` | text | yes | Notes. |

## project_confirmation.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `work` | object | no | The confirmed project or job. |
| `work.code` | text | no | Readable code. |
| `work.name` | text | no | Name. |
| `work.description` | text | yes | Description. |
| `work.client_reference` | text | yes | Client reference. |
| `work.po_number` | text | yes | Purchase order number. |
| `work.start_on` | object | yes | Start date. |
| `work.start_on.date` | date | no | The date. |
| `work.start_on.display` | text | no | The date as printed. |
| `work.deadline_on` | object | yes | Deadline. |
| `work.deadline_on.date` | date | no | The date. |
| `work.deadline_on.display` | text | no | The date as printed. |
| `lines` | list | no | Confirmed items. |
| `lines[].position` | integer | no | Position from 1. |
| `lines[].description` | text | no | What was delivered. |
| `lines[].quantity` | decimal | yes | Quantity. |
| `lines[].unit` | text | yes | Unit name. |
| `lines[].rate` | decimal | yes | Price per unit. |
| `lines[].amount` | object | no | Line total. |
| `lines[].amount.amount` | decimal | no | Canonical decimal amount. |
| `lines[].amount.currency` | text | no | ISO 4217 code. |
| `lines[].amount.display` | text | no | The amount as printed. |
| `totals` | object | yes | Totals, when the work is priced. |
| `totals.net` | object | no | Total before taxes. |
| `totals.net.amount` | decimal | no | Canonical decimal amount. |
| `totals.net.currency` | text | no | ISO 4217 code. |
| `totals.net.display` | text | no | The amount as printed. |
| `totals.tax_total` | object | no | Sum of the taxes. |
| `totals.tax_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.tax_total.currency` | text | no | ISO 4217 code. |
| `totals.tax_total.display` | text | no | The amount as printed. |
| `totals.total` | object | no | Total to pay. |
| `totals.total.amount` | decimal | no | Canonical decimal amount. |
| `totals.total.currency` | text | no | ISO 4217 code. |
| `totals.total.display` | text | no | The amount as printed. |
| `totals.base_total` | object | yes | Total in the base currency, for a foreign-currency document. |
| `totals.base_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.base_total.currency` | text | no | ISO 4217 code. |
| `totals.base_total.display` | text | no | The amount as printed. |
| `notes` | text | yes | Notes. |

## job_confirmation.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `work` | object | no | The confirmed project or job. |
| `work.code` | text | no | Readable code. |
| `work.name` | text | no | Name. |
| `work.description` | text | yes | Description. |
| `work.client_reference` | text | yes | Client reference. |
| `work.po_number` | text | yes | Purchase order number. |
| `work.start_on` | object | yes | Start date. |
| `work.start_on.date` | date | no | The date. |
| `work.start_on.display` | text | no | The date as printed. |
| `work.deadline_on` | object | yes | Deadline. |
| `work.deadline_on.date` | date | no | The date. |
| `work.deadline_on.display` | text | no | The date as printed. |
| `lines` | list | no | Confirmed items. |
| `lines[].position` | integer | no | Position from 1. |
| `lines[].description` | text | no | What was delivered. |
| `lines[].quantity` | decimal | yes | Quantity. |
| `lines[].unit` | text | yes | Unit name. |
| `lines[].rate` | decimal | yes | Price per unit. |
| `lines[].amount` | object | no | Line total. |
| `lines[].amount.amount` | decimal | no | Canonical decimal amount. |
| `lines[].amount.currency` | text | no | ISO 4217 code. |
| `lines[].amount.display` | text | no | The amount as printed. |
| `totals` | object | yes | Totals, when the work is priced. |
| `totals.net` | object | no | Total before taxes. |
| `totals.net.amount` | decimal | no | Canonical decimal amount. |
| `totals.net.currency` | text | no | ISO 4217 code. |
| `totals.net.display` | text | no | The amount as printed. |
| `totals.tax_total` | object | no | Sum of the taxes. |
| `totals.tax_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.tax_total.currency` | text | no | ISO 4217 code. |
| `totals.tax_total.display` | text | no | The amount as printed. |
| `totals.total` | object | no | Total to pay. |
| `totals.total.amount` | decimal | no | Canonical decimal amount. |
| `totals.total.currency` | text | no | ISO 4217 code. |
| `totals.total.display` | text | no | The amount as printed. |
| `totals.base_total` | object | yes | Total in the base currency, for a foreign-currency document. |
| `totals.base_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.base_total.currency` | text | no | ISO 4217 code. |
| `totals.base_total.display` | text | no | The amount as printed. |
| `notes` | text | yes | Notes. |

## invoice.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `lines` | list | no | Invoiced lines. |
| `lines[].position` | integer | no | Position from 1. |
| `lines[].description` | text | no | What was delivered. |
| `lines[].quantity` | decimal | yes | Quantity. |
| `lines[].unit` | text | yes | Unit name. |
| `lines[].rate` | decimal | yes | Price per unit. |
| `lines[].amount` | object | no | Line total. |
| `lines[].amount.amount` | decimal | no | Canonical decimal amount. |
| `lines[].amount.currency` | text | no | ISO 4217 code. |
| `lines[].amount.display` | text | no | The amount as printed. |
| `components` | list | no | Discounts, surcharges and taxes. |
| `components[].kind` | text | no | Stable component code. |
| `components[].label` | text | no | Printed label. |
| `components[].percent` | decimal | yes | Percentage, when the component is one. |
| `components[].amount` | object | no | Signed amount. |
| `components[].amount.amount` | decimal | no | Canonical decimal amount. |
| `components[].amount.currency` | text | no | ISO 4217 code. |
| `components[].amount.display` | text | no | The amount as printed. |
| `totals` | object | no | Stored totals. |
| `totals.net` | object | no | Total before taxes. |
| `totals.net.amount` | decimal | no | Canonical decimal amount. |
| `totals.net.currency` | text | no | ISO 4217 code. |
| `totals.net.display` | text | no | The amount as printed. |
| `totals.tax_total` | object | no | Sum of the taxes. |
| `totals.tax_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.tax_total.currency` | text | no | ISO 4217 code. |
| `totals.tax_total.display` | text | no | The amount as printed. |
| `totals.total` | object | no | Total to pay. |
| `totals.total.amount` | decimal | no | Canonical decimal amount. |
| `totals.total.currency` | text | no | ISO 4217 code. |
| `totals.total.display` | text | no | The amount as printed. |
| `totals.base_total` | object | yes | Total in the base currency, for a foreign-currency document. |
| `totals.base_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.base_total.currency` | text | no | ISO 4217 code. |
| `totals.base_total.display` | text | no | The amount as printed. |
| `fx` | object | yes | Exchange rate of a foreign-currency document. |
| `fx.base_currency` | text | no | Base currency. |
| `fx.rate` | decimal | no | Base-currency units per unit of the document currency. |
| `fx.rate_on` | object | no | Date of the rate. |
| `fx.rate_on.date` | date | no | The date. |
| `fx.rate_on.display` | text | no | The date as printed. |
| `payment_terms_days` | integer | yes | Payment terms in days. |
| `notes` | text | yes | Notes. |

## credit_note.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `invoice` | object | no | The credited invoice. |
| `invoice.number` | text | no | Legal number of the invoice. |
| `invoice.issue_on` | object | no | Its issue date. |
| `invoice.issue_on.date` | date | no | The date. |
| `invoice.issue_on.display` | text | no | The date as printed. |
| `lines` | list | no | Credited lines. |
| `lines[].position` | integer | no | Position from 1. |
| `lines[].description` | text | no | What was delivered. |
| `lines[].quantity` | decimal | yes | Quantity. |
| `lines[].unit` | text | yes | Unit name. |
| `lines[].rate` | decimal | yes | Price per unit. |
| `lines[].amount` | object | no | Line total. |
| `lines[].amount.amount` | decimal | no | Canonical decimal amount. |
| `lines[].amount.currency` | text | no | ISO 4217 code. |
| `lines[].amount.display` | text | no | The amount as printed. |
| `components` | list | no | Discounts, surcharges and taxes. |
| `components[].kind` | text | no | Stable component code. |
| `components[].label` | text | no | Printed label. |
| `components[].percent` | decimal | yes | Percentage, when the component is one. |
| `components[].amount` | object | no | Signed amount. |
| `components[].amount.amount` | decimal | no | Canonical decimal amount. |
| `components[].amount.currency` | text | no | ISO 4217 code. |
| `components[].amount.display` | text | no | The amount as printed. |
| `totals` | object | no | Stored totals. |
| `totals.net` | object | no | Total before taxes. |
| `totals.net.amount` | decimal | no | Canonical decimal amount. |
| `totals.net.currency` | text | no | ISO 4217 code. |
| `totals.net.display` | text | no | The amount as printed. |
| `totals.tax_total` | object | no | Sum of the taxes. |
| `totals.tax_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.tax_total.currency` | text | no | ISO 4217 code. |
| `totals.tax_total.display` | text | no | The amount as printed. |
| `totals.total` | object | no | Total to pay. |
| `totals.total.amount` | decimal | no | Canonical decimal amount. |
| `totals.total.currency` | text | no | ISO 4217 code. |
| `totals.total.display` | text | no | The amount as printed. |
| `totals.base_total` | object | yes | Total in the base currency, for a foreign-currency document. |
| `totals.base_total.amount` | decimal | no | Canonical decimal amount. |
| `totals.base_total.currency` | text | no | ISO 4217 code. |
| `totals.base_total.display` | text | no | The amount as printed. |
| `fx` | object | yes | Exchange rate of a foreign-currency document. |
| `fx.base_currency` | text | no | Base currency. |
| `fx.rate` | decimal | no | Base-currency units per unit of the document currency. |
| `fx.rate_on` | object | no | Date of the rate. |
| `fx.rate_on.date` | date | no | The date. |
| `fx.rate_on.display` | text | no | The date as printed. |
| `notes` | text | yes | Notes. |

## payment_summary.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `movement` | object | no | The payment or refund. |
| `movement.code` | text | no | Readable code. |
| `movement.date` | object | no | Date of the movement. |
| `movement.date.date` | date | no | The date. |
| `movement.date.display` | text | no | The date as printed. |
| `movement.method` | text | yes | Payment method. |
| `movement.reference` | text | yes | External reference. |
| `movement.amount` | object | no | Amount moved. |
| `movement.amount.amount` | decimal | no | Canonical decimal amount. |
| `movement.amount.currency` | text | no | ISO 4217 code. |
| `movement.amount.display` | text | no | The amount as printed. |
| `movement.fee` | object | yes | Fee withheld. |
| `movement.fee.amount` | decimal | no | Canonical decimal amount. |
| `movement.fee.currency` | text | no | ISO 4217 code. |
| `movement.fee.display` | text | no | The amount as printed. |
| `allocations` | list | no | What it settles. |
| `allocations[].document_number` | text | no | Number of the document settled. |
| `allocations[].amount` | object | no | Amount allocated to it. |
| `allocations[].amount.amount` | decimal | no | Canonical decimal amount. |
| `allocations[].amount.currency` | text | no | ISO 4217 code. |
| `allocations[].amount.display` | text | no | The amount as printed. |
| `unallocated` | object | yes | The part not allocated. |
| `unallocated.amount` | decimal | no | Canonical decimal amount. |
| `unallocated.currency` | text | no | ISO 4217 code. |
| `unallocated.display` | text | no | The amount as printed. |

## refund_summary.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `movement` | object | no | The payment or refund. |
| `movement.code` | text | no | Readable code. |
| `movement.date` | object | no | Date of the movement. |
| `movement.date.date` | date | no | The date. |
| `movement.date.display` | text | no | The date as printed. |
| `movement.method` | text | yes | Payment method. |
| `movement.reference` | text | yes | External reference. |
| `movement.amount` | object | no | Amount moved. |
| `movement.amount.amount` | decimal | no | Canonical decimal amount. |
| `movement.amount.currency` | text | no | ISO 4217 code. |
| `movement.amount.display` | text | no | The amount as printed. |
| `movement.fee` | object | yes | Fee withheld. |
| `movement.fee.amount` | decimal | no | Canonical decimal amount. |
| `movement.fee.currency` | text | no | ISO 4217 code. |
| `movement.fee.display` | text | no | The amount as printed. |
| `allocations` | list | no | What it settles. |
| `allocations[].document_number` | text | no | Number of the document settled. |
| `allocations[].amount` | object | no | Amount allocated to it. |
| `allocations[].amount.amount` | decimal | no | Canonical decimal amount. |
| `allocations[].amount.currency` | text | no | ISO 4217 code. |
| `allocations[].amount.display` | text | no | The amount as printed. |
| `unallocated` | object | yes | The part not allocated. |
| `unallocated.amount` | decimal | no | Canonical decimal amount. |
| `unallocated.currency` | text | no | ISO 4217 code. |
| `unallocated.display` | text | no | The amount as printed. |

## account_statement.v1

| Variable | Type | Optional | Description |
|---|---|---|---|
| `schema` | object | no | Schema identity. |
| `schema.type` | text | no | Document type of the schema. |
| `schema.major` | integer | no | Major version of the schema. |
| `formatter` | integer | no | Version of the display formatter. |
| `document` | object | no | Document head. |
| `document.language` | text | no | Document language, `it` or `en`. |
| `document.draft` | boolean | no | True in the preview of a draft. |
| `document.number` | text | yes | Legal number; `null` in a draft and in unnumbered documents. |
| `document.issue_on` | date | yes | Issue date. |
| `document.due_on` | date | yes | Due date. |
| `document.display` | object | no | Printed forms of the dates. |
| `document.display.issue_on` | text | yes | Issue date as printed. |
| `document.display.due_on` | text | yes | Due date as printed. |
| `issuer` | object | no | The business. |
| `issuer.legal_name` | text | no | Legal name of the business. |
| `issuer.address` | text | no | Postal address. |
| `issuer.country` | text | yes | Country code. |
| `issuer.vat_id` | text | yes | VAT number. |
| `issuer.tax_code` | text | yes | Tax code. |
| `issuer.email` | text | yes | Email address. |
| `issuer.phone` | text | yes | Telephone number. |
| `issuer.payment_details` | text | yes | How to pay. |
| `issuer.logo` | text | yes | Path of the logo inside the render bundle. |
| `client` | object | no | The client. |
| `client.name` | text | no | Name of the client. |
| `client.company` | text | yes | Company name. |
| `client.address` | text | yes | Postal address. |
| `client.country` | text | yes | Country code. |
| `client.vat_id` | text | yes | VAT number. |
| `client.tax_code` | text | yes | Tax code. |
| `period` | object | no | Period of the statement. |
| `period.from` | object | no | First day. |
| `period.from.date` | date | no | The date. |
| `period.from.display` | text | no | The date as printed. |
| `period.to` | object | no | Last day. |
| `period.to.date` | date | no | The date. |
| `period.to.display` | text | no | The date as printed. |
| `entries` | list | no | Movements of the period. |
| `entries[].date` | object | no | Effective date. |
| `entries[].date.date` | date | no | The date. |
| `entries[].date.display` | text | no | The date as printed. |
| `entries[].kind` | text | no | Stable entry code. |
| `entries[].reference` | text | no | Document number or movement code. |
| `entries[].amount` | object | no | Signed amount. |
| `entries[].amount.amount` | decimal | no | Canonical decimal amount. |
| `entries[].amount.currency` | text | no | ISO 4217 code. |
| `entries[].amount.display` | text | no | The amount as printed. |
| `balances` | list | no | Balances, one per currency. |
| `balances[].opening` | object | no | Balance at the start of the period. |
| `balances[].opening.amount` | decimal | no | Canonical decimal amount. |
| `balances[].opening.currency` | text | no | ISO 4217 code. |
| `balances[].opening.display` | text | no | The amount as printed. |
| `balances[].closing` | object | no | Balance at its end. |
| `balances[].closing.amount` | decimal | no | Canonical decimal amount. |
| `balances[].closing.currency` | text | no | ISO 4217 code. |
| `balances[].closing.display` | text | no | The amount as printed. |
