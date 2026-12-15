// WordLegger built-in template. SPDX-License-Identifier: CC0-1.0
// Prints the snapshot's display strings; every figure is computed by the core.
#let data = json("data.json")
#let params = json("params.json")
#let language = data.document.language
#let strings = json("strings.json").at(language)
#let accent = rgb(params.accent)

// An optional member may be absent or null.
#let get(object, key) = if object != none { object.at(key, default: none) }
#let multiline(value) = value.split("\n").join(linebreak())
// Quantities, rates and percentages have no display form: only the mark changes.
#let localized(value) = if value != none { value.replace(".", strings.decimal_mark) }
#let detail(name, value) = if value != none [#name: #multiline(value) \ ]
#let block-of(name, value) = if value != none [
  #v(4mm)
  *#name* \
  #multiline(value)
]
#let heading-cells(..names) = table.header(..names.pos().map(name => strong(name)))

#let number = get(data.document, "number")
#set document(
  title: if number == none { strings.title } else { strings.title + " " + number },
  author: data.issuer.legal_name,
)
#set page(
  paper: "a4",
  margin: float(params.margin_mm) * 1mm,
  footer: context {
    set text(size: 8pt)
    params.footer
    h(1fr)
    counter(page).display("1 / 1", both: true)
  },
)
#set text(
  font: "Libertinus Serif",
  lang: language,
  size: if params.layout == "compact" { 9pt } else { 10.5pt },
)
#set table(stroke: (x: none, y: 0.4pt + luma(200)))

#let logo = get(data.issuer, "logo")
#if params.show_logo and logo != none [#image(logo, width: 35mm)]
*#data.issuer.legal_name* \
#multiline(data.issuer.address) \
#if get(data.issuer, "country") != none [#get(data.issuer, "country") \ ]
#detail(strings.vat_id, get(data.issuer, "vat_id"))
#detail(strings.tax_code, get(data.issuer, "tax_code"))
#detail(strings.email, get(data.issuer, "email"))
#detail(strings.phone, get(data.issuer, "phone"))

#let client = get(data, "client")
#if client != none [
  #align(right, block(width: 45%, align(left)[
    #strings.recipient \
    *#client.name* \
    #if get(client, "company") != none [#get(client, "company") \ ]
    #if get(client, "address") != none [#multiline(client.address) \ ]
    #if get(client, "country") != none [#get(client, "country") \ ]
    #detail(strings.vat_id, get(client, "vat_id"))
    #detail(strings.tax_code, get(client, "tax_code"))
  ]))
]

#v(6mm)
#text(size: 17pt, weight: "bold", fill: accent)[#strings.title]
#if data.document.draft [#h(4mm) #text(size: 17pt, fill: luma(130))[#strings.draft]]

#detail(strings.number, number)
#detail(strings.issue_on, get(data.document.display, "issue_on"))
#detail(strings.due_on, get(data.document.display, "due_on"))

#v(4mm)
#table(
  columns: (1fr, auto, auto, auto, auto),
  align: (column, _) => if column == 0 { left } else { right },
  heading-cells(strings.description, strings.quantity, strings.unit, strings.rate, strings.amount),
  ..data.lines.map(line => (
    multiline(line.description),
    [#localized(get(line, "quantity"))],
    [#get(line, "unit")],
    [#localized(get(line, "rate"))],
    line.amount.display,
  )).flatten(),
)

#let component-cells(components) = components.map(component => {
  let percent = localized(get(component, "percent"))
  (
    [#component.label#if percent != none [ (#percent%)]],
    component.amount.display,
  )
}).flatten()
#let totals = get(data, "totals")
#if totals != none {
  let base = get(totals, "base_total")
  align(right, table(
    columns: (auto, auto),
    align: (left, right),
    stroke: none,
    // The net already includes every component but the taxes.
    ..component-cells(data.components.filter(component => component.kind != "tax")),
    strings.net, totals.net.display,
    ..component-cells(data.components.filter(component => component.kind == "tax")),
    strings.tax_total, totals.tax_total.display,
    strong(strings.total), strong(totals.total.display),
    ..if base != none { (strings.base_total, base.display) },
  ))
}

#let fx = get(data, "fx")
#if fx != none [
  #strings.exchange_rate: 1 #data.totals.total.currency = #localized(fx.rate) #fx.base_currency \
  #strings.exchange_rate_date: #fx.rate_on.display
]

#let terms = get(data, "payment_terms_days")
#if terms != none [#strings.payment_terms: #terms #strings.days]
#block-of(strings.payment_details, get(data.issuer, "payment_details"))

#block-of(strings.notes, get(data, "notes"))
