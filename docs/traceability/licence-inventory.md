# Licence inventory (NFR-M5-10)

Every third-party crate the render worker links, every font the compiler is given and every bundled asset, with the licence it declares. Checked by `python3 tests/check_architecture.py`: the crate table must equal the normal-dependency closure of `wordlegger-render-worker` in `cargo metadata --locked` (both supported targets), with the licence Cargo declares. A crate added, removed or relicensed fails the check until this file is regenerated.

- Scope: the whole worker closure, including crates already locked for M1 to M4 (for example serde). The two workspace members in it (`wl-documents`, the worker) are AGPL-3.0-or-later like the rest of the repository and are not listed.
- Licences are the SPDX-style expressions the crates declare. No review of their compatibility with the AGPL-3.0-or-later distribution was done here; none of the declared expressions names a GPL-family or proprietary licence (figures below). Legal review stays with the owner.
- The GUI, the CLI and MCP link none of the Typst compiler crates; `typst-syntax`, `typst-timing` and `typst-utils` (the parser and helpers) are the only Typst crates in their closures (architecture check).
- Fonts and assets below were read from the `typst-assets 0.14.2` crate (`NOTICE`, `src/lib.rs`) in the local cargo registry, not from an upstream copy.


Crates: 332 third-party crates. Direct: 11.

## Crates linked into the render worker

| Crate | Version | Licence | Role |
| --- | --- | --- | --- |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | transitive |
| aho-corasick | 1.1.5 | Unlicense OR MIT | transitive |
| approx | 0.5.1 | Apache-2.0 | transitive |
| arrayref | 0.3.9 | BSD-2-Clause | transitive |
| arrayvec | 0.7.9 | MIT OR Apache-2.0 | transitive |
| az | 1.3.0 | MIT/Apache-2.0 | transitive |
| base64 | 0.22.1 | MIT OR Apache-2.0 | transitive |
| base64 | 0.23.1 | MIT OR Apache-2.0 | transitive |
| biblatex | 0.11.0 | MIT OR Apache-2.0 | transitive |
| bincode | 1.3.3 | MIT | transitive |
| bit-set | 0.8.0 | Apache-2.0 OR MIT | transitive |
| bit-vec | 0.8.0 | Apache-2.0 OR MIT | transitive |
| bitflags | 1.3.2 | MIT/Apache-2.0 | transitive |
| bitflags | 2.13.2 | MIT OR Apache-2.0 | transitive |
| block-buffer | 0.12.1 | MIT OR Apache-2.0 | transitive |
| borsh | 1.9.0 | MIT OR Apache-2.0 | transitive |
| borsh-derive | 1.9.0 | Apache-2.0 | transitive |
| bumpalo | 3.20.4 | MIT OR Apache-2.0 | transitive |
| by_address | 1.2.1 | MIT OR Apache-2.0 | transitive |
| bytemuck | 1.25.2 | Zlib OR Apache-2.0 OR MIT | transitive |
| bytemuck_derive | 1.12.1 | Zlib OR Apache-2.0 OR MIT | transitive |
| byteorder-lite | 0.1.0 | Unlicense OR MIT | transitive |
| bytes | 1.12.2 | MIT | transitive |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 | transitive |
| chinese-number | 0.7.8 | MIT | transitive |
| chinese-variant | 1.1.6 | MIT | transitive |
| ciborium | 0.2.2 | Apache-2.0 | transitive |
| ciborium-io | 0.2.2 | Apache-2.0 | transitive |
| ciborium-ll | 0.2.2 | Apache-2.0 | transitive |
| citationberg | 0.6.1 | MIT OR Apache-2.0 | transitive |
| cmov | 0.5.4 | Apache-2.0 OR MIT | transitive |
| cobs | 0.3.0 | MIT OR Apache-2.0 | transitive |
| codex | 0.2.0 | Apache-2.0 | transitive |
| color_quant | 1.1.0 | MIT | transitive |
| comemo | 0.5.1 | MIT OR Apache-2.0 | transitive |
| comemo-macros | 0.5.1 | MIT OR Apache-2.0 | transitive |
| const-oid | 0.10.3 | Apache-2.0 OR MIT | transitive |
| constant_time_eq | 0.6.2 | CC0-1.0 OR MIT-0 OR Apache-2.0 | transitive |
| core_maths | 0.1.1 | MIT | transitive |
| cpufeatures | 0.3.1 | MIT OR Apache-2.0 | transitive |
| crc32fast | 1.5.6 | MIT OR Apache-2.0 | transitive |
| crossbeam-deque | 0.8.8 | MIT OR Apache-2.0 | transitive |
| crossbeam-epoch | 0.9.21 | MIT OR Apache-2.0 | transitive |
| crossbeam-utils | 0.8.23 | MIT OR Apache-2.0 | transitive |
| crypto-common | 0.2.2 | MIT OR Apache-2.0 | transitive |
| csv | 1.4.0 | Unlicense/MIT | transitive |
| csv-core | 0.1.13 | Unlicense/MIT | transitive |
| ctutils | 0.4.9 | Apache-2.0 OR MIT | transitive |
| data-url | 0.3.2 | MIT OR Apache-2.0 | transitive |
| deranged | 0.5.9 | MIT OR Apache-2.0 | transitive |
| digest | 0.11.3 | MIT OR Apache-2.0 | transitive |
| displaydoc | 0.2.7 | MIT OR Apache-2.0 | transitive |
| ecow | 0.2.6 | MIT OR Apache-2.0 | transitive |
| either | 1.19.0 | MIT OR Apache-2.0 | transitive |
| embedded-io | 0.4.0 | MIT OR Apache-2.0 | transitive |
| embedded-io | 0.6.1 | MIT OR Apache-2.0 | transitive |
| enum-ordinalize | 4.4.2 | MIT | transitive |
| enum-ordinalize-derive | 4.4.2 | MIT | transitive |
| equivalent | 1.0.3 | Apache-2.0 OR MIT | transitive |
| euclid | 0.22.14 | MIT OR Apache-2.0 | transitive |
| fancy-regex | 0.16.2 | MIT | transitive |
| fastrand | 2.5.0 | Apache-2.0 OR MIT | transitive |
| fax | 0.2.7 | MIT | transitive |
| fdeflate | 0.3.7 | MIT OR Apache-2.0 | transitive |
| flate2 | 1.1.11 | MIT OR Apache-2.0 | transitive |
| float-cmp | 0.10.0 | MIT | transitive |
| float-cmp | 0.9.0 | MIT | transitive |
| fnv | 1.0.7 | Apache-2.0 / MIT | transitive |
| font-types | 0.10.1 | MIT OR Apache-2.0 | transitive |
| font-types | 0.11.3 | MIT OR Apache-2.0 | transitive |
| fontconfig-parser | 0.5.9 | MIT | transitive |
| fontdb | 0.23.0 | MIT | transitive |
| form_urlencoded | 1.2.3 | MIT OR Apache-2.0 | transitive |
| getrandom | 0.2.17 | MIT OR Apache-2.0 | transitive |
| getrandom | 0.3.4 | MIT OR Apache-2.0 | transitive |
| getrandom | 0.4.3 | MIT OR Apache-2.0 | transitive |
| gif | 0.13.3 | MIT OR Apache-2.0 | transitive |
| gif | 0.14.2 | MIT OR Apache-2.0 | transitive |
| glidesort | 0.1.2 | MIT OR Apache-2.0 | transitive |
| half | 2.7.1 | MIT OR Apache-2.0 | transitive |
| hashbrown | 0.17.2 | MIT OR Apache-2.0 | transitive |
| hayagriva | 0.9.1 | MIT OR Apache-2.0 | transitive |
| hayro | 0.4.0 | Apache-2.0 | transitive |
| hayro-font | 0.3.0 | Apache-2.0 | transitive |
| hayro-interpret | 0.4.0 | Apache-2.0 | transitive |
| hayro-svg | 0.2.0 | Apache-2.0 | transitive |
| hayro-syntax | 0.4.0 | Apache-2.0 | transitive |
| hayro-write | 0.3.0 | Apache-2.0 | transitive |
| heck | 0.5.0 | MIT OR Apache-2.0 | transitive |
| hybrid-array | 0.4.15 | MIT OR Apache-2.0 | transitive |
| hypher | 0.1.8 | MIT OR Apache-2.0 | transitive |
| icu_collections | 1.5.0 | Unicode-3.0 | transitive |
| icu_collections | 2.4.0 | Unicode-3.0 | transitive |
| icu_locale_core | 2.4.0 | Unicode-3.0 | transitive |
| icu_locid | 1.5.0 | Unicode-3.0 | transitive |
| icu_locid_transform | 1.5.0 | Unicode-3.0 | transitive |
| icu_locid_transform_data | 1.5.1 | Unicode-3.0 | transitive |
| icu_normalizer | 2.4.0 | Unicode-3.0 | transitive |
| icu_normalizer_data | 2.4.0 | Unicode-3.0 | transitive |
| icu_properties | 1.5.1 | Unicode-3.0 | transitive |
| icu_properties | 2.4.0 | Unicode-3.0 | transitive |
| icu_properties_data | 1.5.1 | Unicode-3.0 | transitive |
| icu_properties_data | 2.4.0 | Unicode-3.0 | transitive |
| icu_provider | 1.5.0 | Unicode-3.0 | transitive |
| icu_provider | 2.4.0 | Unicode-3.0 | transitive |
| icu_provider_adapters | 1.5.0 | Unicode-3.0 | transitive |
| icu_provider_blob | 1.5.0 | Unicode-3.0 | transitive |
| icu_provider_macros | 1.5.0 | Unicode-3.0 | transitive |
| icu_segmenter | 1.5.0 | Unicode-3.0 | transitive |
| icu_segmenter_data | 1.5.1 | Unicode-3.0 | transitive |
| idna | 1.1.0 | MIT OR Apache-2.0 | transitive |
| idna_adapter | 1.2.2 | Apache-2.0 OR MIT | transitive |
| image | 0.25.10 | MIT OR Apache-2.0 | transitive |
| image-webp | 0.2.5 | MIT OR Apache-2.0 | transitive |
| imagesize | 0.13.0 | MIT | transitive |
| imagesize | 0.14.0 | MIT | transitive |
| indexmap | 2.14.2 | Apache-2.0 OR MIT | transitive |
| infer | 0.19.0 | MIT | transitive |
| itoa | 1.0.19 | MIT OR Apache-2.0 | transitive |
| kamadak-exif | 0.6.2 | BSD-2-Clause | transitive |
| krilla | 0.6.0 | MIT OR Apache-2.0 | transitive |
| krilla-svg | 0.3.0 | MIT OR Apache-2.0 | transitive |
| kurbo | 0.11.3 | Apache-2.0 OR MIT | transitive |
| kurbo | 0.12.0 | Apache-2.0 OR MIT | transitive |
| kurbo | 0.13.1 | Apache-2.0 OR MIT | transitive |
| libc | 0.2.191 | MIT OR Apache-2.0 | direct (worker) |
| libm | 0.2.16 | MIT | transitive |
| linked-hash-map | 0.5.6 | MIT/Apache-2.0 | transitive |
| lipsum | 0.9.1 | MIT | transitive |
| litemap | 0.7.5 | Unicode-3.0 | transitive |
| litemap | 0.8.3 | Unicode-3.0 | transitive |
| lock_api | 0.4.14 | MIT OR Apache-2.0 | transitive |
| log | 0.4.35 | MIT OR Apache-2.0 | transitive |
| memchr | 2.8.4 | Unlicense OR MIT | transitive |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 | transitive |
| miniz_oxide | 0.8.9 | MIT OR Zlib OR Apache-2.0 | transitive |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 | transitive |
| moxcms | 0.7.11 | BSD-3-Clause OR Apache-2.0 | transitive |
| moxcms | 0.8.1 | BSD-3-Clause OR Apache-2.0 | transitive |
| mutate_once | 0.1.2 | BSD-2-Clause | transitive |
| num-bigint | 0.4.8 | MIT OR Apache-2.0 | transitive |
| num-conv | 0.2.2 | MIT OR Apache-2.0 | transitive |
| num-integer | 0.1.47 | MIT OR Apache-2.0 | transitive |
| num-traits | 0.2.19 | MIT OR Apache-2.0 | transitive |
| once_cell | 1.21.4 | MIT OR Apache-2.0 | transitive |
| palette | 0.7.7 | MIT OR Apache-2.0 | transitive |
| palette_derive | 0.7.7 | MIT OR Apache-2.0 | transitive |
| palette_math | 0.7.7 | MIT OR Apache-2.0 | transitive |
| parking_lot | 0.12.5 | MIT OR Apache-2.0 | transitive |
| parking_lot_core | 0.9.12 | MIT OR Apache-2.0 | transitive |
| paste | 1.0.15 | MIT OR Apache-2.0 | transitive |
| pdf-writer | 0.14.0 | MIT OR Apache-2.0 | transitive |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 | transitive |
| phf | 0.13.1 | MIT | transitive |
| phf_generator | 0.13.1 | MIT | transitive |
| phf_macros | 0.13.1 | MIT | transitive |
| phf_shared | 0.13.1 | MIT | transitive |
| pico-args | 0.5.0 | MIT | transitive |
| pixglyph | 0.6.1 | Apache-2.0 | transitive |
| plist | 1.10.5 | MIT | transitive |
| png | 0.17.16 | MIT OR Apache-2.0 | transitive |
| png | 0.18.1 | MIT OR Apache-2.0 | transitive |
| polycool | 0.4.0 | MIT OR Apache-2.0 | transitive |
| portable-atomic | 1.15.0 | Apache-2.0 OR MIT | transitive |
| postcard | 1.2.0 | MIT OR Apache-2.0 | transitive |
| potential_utf | 0.1.6 | Unicode-3.0 | transitive |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 | transitive |
| ppv-lite86 | 0.2.21 | MIT OR Apache-2.0 | transitive |
| proc-macro-crate | 3.5.0 | MIT OR Apache-2.0 | transitive |
| proc-macro-hack | 0.5.20+deprecated | MIT OR Apache-2.0 | transitive |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 | transitive |
| psm | 0.1.32 | MIT OR Apache-2.0 | transitive |
| pxfm | 0.1.30 | BSD-3-Clause OR Apache-2.0 | transitive |
| qcms | 0.3.0 | MIT | transitive |
| quick-error | 2.0.1 | MIT/Apache-2.0 | transitive |
| quick-xml | 0.38.4 | MIT | transitive |
| quick-xml | 0.42.0 | MIT | transitive |
| quote | 1.0.47 | MIT OR Apache-2.0 | transitive |
| rand | 0.8.8 | MIT OR Apache-2.0 | transitive |
| rand | 0.9.5 | MIT OR Apache-2.0 | transitive |
| rand_chacha | 0.3.1 | MIT OR Apache-2.0 | transitive |
| rand_chacha | 0.9.0 | MIT OR Apache-2.0 | transitive |
| rand_core | 0.10.1 | MIT OR Apache-2.0 | transitive |
| rand_core | 0.6.4 | MIT OR Apache-2.0 | transitive |
| rand_core | 0.9.5 | MIT OR Apache-2.0 | transitive |
| rayon | 1.12.0 | MIT OR Apache-2.0 | transitive |
| rayon-core | 1.13.0 | MIT OR Apache-2.0 | transitive |
| read-fonts | 0.35.0 | MIT OR Apache-2.0 | transitive |
| read-fonts | 0.39.2 | MIT OR Apache-2.0 | transitive |
| regex | 1.13.2 | MIT OR Apache-2.0 | transitive |
| regex-automata | 0.4.19 | MIT OR Apache-2.0 | transitive |
| regex-syntax | 0.8.12 | MIT OR Apache-2.0 | transitive |
| resvg | 0.45.1 | Apache-2.0 OR MIT | transitive |
| rgb | 0.8.53 | MIT | transitive |
| roman-numerals-rs | 3.1.0 | 0BSD OR CC0-1.0 | transitive |
| roxmltree | 0.20.0 | MIT OR Apache-2.0 | transitive |
| roxmltree | 0.21.2 | MIT OR Apache-2.0 | transitive |
| rust_decimal | 1.43.0 | MIT | transitive |
| rustc-hash | 2.1.4 | Apache-2.0 OR MIT | transitive |
| rustybuzz | 0.20.1 | MIT | transitive |
| ryu | 1.0.23 | Apache-2.0 OR BSL-1.0 | transitive |
| same-file | 1.0.6 | Unlicense/MIT | transitive |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 | transitive |
| serde | 1.0.229 | MIT OR Apache-2.0 | direct (wl-documents) |
| serde_core | 1.0.229 | MIT OR Apache-2.0 | transitive |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 | transitive |
| serde_json | 1.0.154 | MIT OR Apache-2.0 | direct (wl-documents, worker) |
| serde_spanned | 0.6.9 | MIT OR Apache-2.0 | transitive |
| serde_yaml | 0.9.34+deprecated | MIT OR Apache-2.0 | transitive |
| sha2 | 0.11.3 | MIT OR Apache-2.0 | direct (wl-documents) |
| simd-adler32 | 0.3.10 | MIT | transitive |
| simplecss | 0.2.2 | Apache-2.0 OR MIT | transitive |
| siphasher | 1.0.4 | MIT OR Apache-2.0 | transitive |
| skrifa | 0.37.0 | MIT OR Apache-2.0 | transitive |
| skrifa | 0.42.1 | MIT OR Apache-2.0 | transitive |
| slab | 0.4.12 | MIT | transitive |
| slotmap | 1.1.1 | Zlib | transitive |
| smallvec | 1.16.6 | MIT OR Apache-2.0 | transitive |
| spin | 0.9.9 | MIT | transitive |
| stable_deref_trait | 1.2.1 | MIT OR Apache-2.0 | transitive |
| stacker | 0.1.25 | MIT OR Apache-2.0 | transitive |
| strict-num | 0.1.1 | MIT | transitive |
| strum | 0.27.2 | MIT | transitive |
| strum_macros | 0.27.2 | MIT | transitive |
| subsetter | 0.2.6 | MIT OR Apache-2.0 | transitive |
| subtle | 2.6.1 | BSD-3-Clause | transitive |
| svgtypes | 0.15.3 | Apache-2.0 OR MIT | transitive |
| syn | 2.0.119 | MIT OR Apache-2.0 | transitive |
| syn | 3.0.10 | MIT OR Apache-2.0 | transitive |
| synstructure | 0.13.2 | MIT | transitive |
| synstructure | 0.14.0 | MIT | transitive |
| syntect | 5.3.0 | MIT | transitive |
| thin-vec | 0.2.21 | MIT OR Apache-2.0 | transitive |
| thiserror | 2.0.21 | MIT OR Apache-2.0 | transitive |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 | transitive |
| tiff | 0.11.3 | MIT | transitive |
| time | 0.3.55 | MIT OR Apache-2.0 | transitive |
| time-core | 0.1.9 | MIT OR Apache-2.0 | transitive |
| time-macros | 0.2.32 | MIT OR Apache-2.0 | transitive |
| tiny-skia | 0.11.4 | BSD-3-Clause | transitive |
| tiny-skia-path | 0.11.4 | BSD-3-Clause | transitive |
| tinystr | 0.7.6 | Unicode-3.0 | transitive |
| tinystr | 0.8.5 | Unicode-3.0 | transitive |
| tinyvec | 1.13.3 | Zlib OR Apache-2.0 OR MIT | transitive |
| toml | 0.8.23 | MIT OR Apache-2.0 | transitive |
| toml_datetime | 0.6.11 | MIT OR Apache-2.0 | transitive |
| toml_datetime | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | transitive |
| toml_edit | 0.22.27 | MIT OR Apache-2.0 | transitive |
| toml_edit | 0.25.21+spec-1.1.0 | MIT OR Apache-2.0 | transitive |
| toml_parser | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | transitive |
| toml_write | 0.1.2 | MIT OR Apache-2.0 | transitive |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 | transitive |
| two-face | 0.4.5 | MIT OR Apache-2.0 | transitive |
| typed-arena | 2.0.2 | MIT | transitive |
| typed-path | 0.13.0 | MIT OR Apache-2.0 | transitive |
| typenum | 1.20.1 | MIT OR Apache-2.0 | transitive |
| typst | 0.14.2 | Apache-2.0 | direct (worker) |
| typst-assets | 0.14.2 | Apache-2.0 | direct (worker) |
| typst-eval | 0.14.2 | Apache-2.0 | transitive |
| typst-html | 0.14.2 | Apache-2.0 | transitive |
| typst-layout | 0.14.2 | Apache-2.0 | transitive |
| typst-library | 0.14.2 | Apache-2.0 | transitive |
| typst-macros | 0.14.2 | Apache-2.0 | transitive |
| typst-pdf | 0.14.2 | Apache-2.0 | direct (worker) |
| typst-realize | 0.14.2 | Apache-2.0 | transitive |
| typst-render | 0.14.2 | Apache-2.0 | direct (worker) |
| typst-svg | 0.14.2 | Apache-2.0 | transitive |
| typst-syntax | 0.14.2 | Apache-2.0 | direct (wl-documents) |
| typst-timing | 0.14.2 | Apache-2.0 | transitive |
| typst-utils | 0.14.2 | Apache-2.0 | transitive |
| unic-langid | 0.9.6 | MIT OR Apache-2.0 | transitive |
| unic-langid-impl | 0.9.6 | MIT OR Apache-2.0 | transitive |
| unic-langid-macros | 0.9.6 | MIT OR Apache-2.0 | transitive |
| unic-langid-macros-impl | 0.9.6 | MIT OR Apache-2.0 | transitive |
| unicode-bidi | 0.3.18 | MIT OR Apache-2.0 | transitive |
| unicode-bidi-mirroring | 0.4.0 | MIT/Apache-2.0 | transitive |
| unicode-ccc | 0.4.0 | MIT/Apache-2.0 | transitive |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | transitive |
| unicode-math-class | 0.1.0 | MIT OR Apache-2.0 | transitive |
| unicode-normalization | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | transitive |
| unicode-properties | 0.1.5 | (MIT OR Apache-2.0) AND Unicode-3.0 | transitive |
| unicode-script | 0.5.9 | MIT OR Apache-2.0 | transitive |
| unicode-segmentation | 1.13.3 | MIT OR Apache-2.0 | transitive |
| unicode-vo | 0.1.0 | MIT/Apache-2.0 | transitive |
| unsafe-libyaml | 0.2.11 | MIT | transitive |
| unscanny | 0.1.0 | MIT OR Apache-2.0 | transitive |
| url | 2.5.9 | MIT OR Apache-2.0 | transitive |
| usvg | 0.45.1 | Apache-2.0 OR MIT | transitive |
| utf8_iter | 1.1.0 | Apache-2.0 OR MIT | transitive |
| utf_types | 1.0.0 | Apache-2.0 OR MIT | transitive |
| walkdir | 2.5.1 | Unlicense/MIT | transitive |
| wasmi | 0.51.5 | MIT/Apache-2.0 | transitive |
| wasmi_collections | 0.51.5 | MIT/Apache-2.0 | transitive |
| wasmi_core | 0.51.5 | MIT/Apache-2.0 | transitive |
| wasmi_ir | 0.51.5 | MIT/Apache-2.0 | transitive |
| wasmparser | 0.228.0 | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | transitive |
| weezl | 0.1.12 | MIT OR Apache-2.0 | transitive |
| winapi-util | 0.1.11 | Unlicense OR MIT | transitive |
| windows-link | 0.2.1 | MIT OR Apache-2.0 | transitive |
| windows-sys | 0.61.2 | MIT OR Apache-2.0 | direct (worker) |
| winnow | 0.7.15 | MIT | transitive |
| winnow | 1.0.5 | MIT | transitive |
| write-fonts | 0.48.1 | MIT OR Apache-2.0 | transitive |
| writeable | 0.5.5 | Unicode-3.0 | transitive |
| writeable | 0.6.4 | Unicode-3.0 | transitive |
| xmlparser | 0.13.6 | MIT/Apache-2.0 | transitive |
| xmlwriter | 0.1.0 | MIT | transitive |
| xmp-writer | 0.3.3 | MIT OR Apache-2.0 | transitive |
| yaml-rust | 0.4.5 | MIT/Apache-2.0 | transitive |
| yoke | 0.7.5 | Unicode-3.0 | transitive |
| yoke | 0.8.4 | Unicode-3.0 | transitive |
| yoke-derive | 0.7.5 | Unicode-3.0 | transitive |
| yoke-derive | 0.8.4 | Unicode-3.0 | transitive |
| zerocopy | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | transitive |
| zerocopy-derive | 0.8.66 | BSD-2-Clause OR Apache-2.0 OR MIT | transitive |
| zerofrom | 0.1.8 | Unicode-3.0 | transitive |
| zerofrom-derive | 0.1.8 | Unicode-3.0 | transitive |
| zeroize | 1.9.2 | Apache-2.0 OR MIT | transitive |
| zeroize_derive | 1.5.0 | Apache-2.0 OR MIT | transitive |
| zerotrie | 0.1.3 | Unicode-3.0 | transitive |
| zerotrie | 0.2.5 | Unicode-3.0 | transitive |
| zerovec | 0.10.4 | Unicode-3.0 | transitive |
| zerovec | 0.11.9 | Unicode-3.0 | transitive |
| zerovec-derive | 0.10.4 | Unicode-3.0 | transitive |
| zerovec-derive | 0.11.7 | Unicode-3.0 | transitive |
| zip | 9.9.0 | MIT | direct (wl-documents) |
| zlib-rs | 0.6.9 | Zlib | transitive |
| zmij | 1.0.23 | MIT | transitive |
| zune-core | 0.4.12 | MIT OR Apache-2.0 OR Zlib | transitive |
| zune-core | 0.5.4 | MIT OR Apache-2.0 OR Zlib | transitive |
| zune-jpeg | 0.4.21 | MIT OR Apache-2.0 OR Zlib | transitive |
| zune-jpeg | 0.5.15 | MIT OR Apache-2.0 OR Zlib | transitive |

## Crates added by M6 outside the render worker

Third-party crates in the normal-dependency closure of `wl-application`, `wl-tabular` and `wl-migration` that the render worker does not link (AD-46, NFR-M6-14). Checked by `python3 tests/check_architecture.py` like the table above: a crate added, removed or relicensed fails the check until this table is updated. The licences are those the crates declare; no licence was accepted on the owner's behalf and compatibility with the AGPL-3.0-or-later distribution stays an owner review item. `wl-tabular` itself is an AGPL-3.0-or-later workspace member and adds no other crate: `csv`, `zip` and `quick-xml 0.42.0` are already inventoried above.

| Crate | Version | Licence | Role |
| --- | --- | --- | --- |
| pulldown-cmark | 0.13.6 | MIT | direct (wl-application, default features off) |
| unicase | 2.10.0 | MIT OR Apache-2.0 | transitive (pulldown-cmark) |

## Fonts

The worker gives the compiler exactly the files returned by `typst_assets::fonts()` (`apps/render-worker/src/world.rs`); no host, template or user font is loaded (spec AD-09, FR-13). `fonts_sha256` of the snapshot identifies this set.

| Font | Files | Licence | Source |
| --- | --- | --- | --- |
| Libertinus Serif | LibertinusSerif-{Regular,Bold,Italic,BoldItalic,Semibold,SemiboldItalic}.otf | OFL-1.1 | typst-assets 0.14.2 NOTICE |
| New Computer Modern | NewCM10-{Regular,Bold,Italic,BoldItalic}.otf | GUST Font License 1.0 | typst-assets 0.14.2 NOTICE |
| New Computer Modern Math | NewCMMath-{Regular,Book,Bold}.otf | GUST Font License 1.0 | typst-assets 0.14.2 NOTICE |
| DejaVu Sans Mono | DejaVuSansMono{,-Bold,-Oblique,-BoldOblique}.ttf | Bitstream Vera licence with the DejaVu changes | typst-assets 0.14.2 NOTICE |

The crate also ships Foxit Type 1 fonts (BSD-style, PDFium authors) and AMS font files; `fonts()` does not return them and the worker does not load them.

## Assets

| Asset | Where | Licence | Source |
| --- | --- | --- | --- |
| ICC profiles sRGB-v4 and sGrey-v4 | typst-assets files/icc | CC0-1.0 | typst-assets 0.14.2 NOTICE |
| ICC profile CMYK-to-XYZ | typst-assets files/icc | Not itemised in the typst-assets NOTICE (its CC0 entry covers only `*-v4.icc`). The crate source says it is based on the CGATS TR 001 profile from the saucecontrol Compact-ICC-Profiles project, which a KDE mirror and an npm readme (web search, 2026-12-15) describe as CC0-1.0. Not verified against the project's own LICENSE file. Treat as CC0-1.0, open for a final check | typst-assets 0.14.2 source; web search |
| ICU data (icu.postcard, icu_cj_segment.postcard) | typst-assets files/icu | Not itemised in the typst-assets NOTICE. The crate source says the files are generated with icu4x-datagen (the CJ file with a Typst-patched fork). ICU4X data is distributed under the Unicode licence (Unicode-3.0, as the icu_*_data crates in this inventory). Inference from ICU4X documentation (web search, 2026-12-15); the crate itself states no licence for the files | typst-assets 0.14.2 source; web search |
| HTML data | typst-assets files/html/data.rs | CC0-1.0 and W3C Document licence, parts derived from W3C and WHATWG data | typst-assets 0.14.2 NOTICE |
| Built-in templates (nine types, Italian and English) | templates/builtin | AGPL-3.0-or-later (this repository) | own work |
| Document schemas and variable reference | templates/schema | AGPL-3.0-or-later (this repository) | own work |

## Fonts bundled in the desktop app

The GUI embeds these files with `include_bytes!` (`apps/gui/src/widgets/palette.rs`) as the canon primary typeface (UI design bible 2.3). egui's own bundled fonts stay behind them as the fallback for symbols and other scripts. The licence text ships next to the files.

| Font | Files | Licence | Source |
| --- | --- | --- | --- |
| Inter 4.1 | apps/gui/assets/fonts/Inter-{Regular,Medium,SemiBold}.ttf | OFL-1.1 (`apps/gui/assets/fonts/Inter-OFL.txt`) | github.com/rsms/inter release v4.1, `extras/ttf` |
| Lucide icons 1.94.0, 32-glyph subset | apps/gui/assets/fonts/Lucide-subset.ttf | ISC (`apps/gui/assets/fonts/Lucide-ISC.txt`, which also carries the MIT notice for the icons derived from Feather) | npm `lucide-static` 1.94.0, `font/lucide.ttf`, subset with fontTools to the code points in `apps/gui/src/widgets/icon.rs` |
| Noto Sans CJK SC 2.004, Regular (static, unmodified) | apps/gui/assets/fonts/NotoSansCJKsc-Regular.otf | OFL-1.1 (`apps/gui/assets/fonts/NotoSansCJK-OFL.txt`, the `LICENSE` file of the same archive) | github.com/notofonts/noto-cjk release tag `Sans2.004`, asset https://github.com/notofonts/noto-cjk/releases/download/Sans2.004/08_NotoSansCJKsc.zip; archive SHA-256 `a927e56f53bd6c3b920bc139c0b94aa36c7d9ad0cf009b159437a1a003581140`; font SHA-256 `2c76254f6fc379fddfce0a7e84fb5385bb135d3e399294f6eeb6680d0365b74b` |
