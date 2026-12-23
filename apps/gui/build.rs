//! Embeds the application icon in the Windows executable.
//!
//! Writes a minimal compiled resource file (`.res`) from
//! `packaging/windows/wordledger.ico` and hands it to the linker, so the build
//! needs no resource compiler and no extra crate. Other targets do nothing.

use std::{env, fs, path::PathBuf};

const ICON: &str = "../../packaging/windows/wordledger.ico";
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// MOVEABLE | PURE | DISCARDABLE, the flags resource compilers give icons.
const MEMORY_FLAGS: u16 = 0x1030;

fn main() {
    println!("cargo:rerun-if-changed={ICON}");
    println!("cargo:rerun-if-changed=build.rs");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let ico = fs::read(ICON).expect("read wordledger.ico");
    let res = icon_resources(&ico).expect("wordledger.ico is not a valid icon file");
    let path = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("wordledger-icon.res");
    fs::write(&path, res).expect("write icon resource");
    println!("cargo:rustc-link-arg-bins={}", path.display());
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// One resource record: header (ordinal type and name) then 4-byte aligned data.
fn record(out: &mut Vec<u8>, kind: u16, id: u16, flags: u16, data: &[u8]) {
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(32u32.to_le_bytes()); // header size
    out.extend([0xFF, 0xFF]);
    out.extend(kind.to_le_bytes());
    out.extend([0xFF, 0xFF]);
    out.extend(id.to_le_bytes());
    out.extend(0u32.to_le_bytes()); // data version
    out.extend(flags.to_le_bytes());
    out.extend(0u16.to_le_bytes()); // language: neutral
    out.extend(0u32.to_le_bytes()); // version
    out.extend(0u32.to_le_bytes()); // characteristics
    out.extend(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

/// Turns an `.ico` file into RT_ICON images plus one RT_GROUP_ICON directory.
fn icon_resources(ico: &[u8]) -> Option<Vec<u8>> {
    if u16_at(ico, 0)? != 0 || u16_at(ico, 2)? != 1 {
        return None;
    }
    let count = u16_at(ico, 4)?;
    let mut out = Vec::new();
    record(&mut out, 0, 0, 0, &[]); // the mandatory empty first record
    let mut group = Vec::new();
    group.extend(0u16.to_le_bytes());
    group.extend(1u16.to_le_bytes());
    group.extend(count.to_le_bytes());
    for n in 0..count {
        let entry = 6 + usize::from(n) * 16;
        let size = u32_at(ico, entry + 8)? as usize;
        let offset = u32_at(ico, entry + 12)? as usize;
        let image = ico.get(offset..offset.checked_add(size)?)?;
        let id = n + 1;
        record(&mut out, RT_ICON, id, MEMORY_FLAGS, image);
        group.extend(ico.get(entry..entry + 12)?); // width .. bytes in resource
        group.extend(id.to_le_bytes());
    }
    record(&mut out, RT_GROUP_ICON, 1, MEMORY_FLAGS, &group);
    Some(out)
}
