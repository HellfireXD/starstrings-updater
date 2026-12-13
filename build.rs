//! Embeds `assets/icon.ico` as the executable's icon (resource id 1) without
//! `rc.exe` or any crates: it writes a binary `.res` file using only `std` and
//! hands it to the MSVC linker.

use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const LANG_EN_US: u16 = 0x0409;
const MEM_FLAGS: u16 = 0x1030; // MOVEABLE | PURE | DISCARDABLE

fn u16_at(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([d[i], d[i + 1]])
}

fn u32_at(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

/// Append one resource entry (numeric type and name) to a `.res` image.
fn push_resource(res: &mut Vec<u8>, ty: u16, id: u16, data: &[u8]) {
    res.extend_from_slice(&(data.len() as u32).to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes()); // header size
    res.extend_from_slice(&[0xFF, 0xFF]);
    res.extend_from_slice(&ty.to_le_bytes());
    res.extend_from_slice(&[0xFF, 0xFF]);
    res.extend_from_slice(&id.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes()); // data version
    res.extend_from_slice(&MEM_FLAGS.to_le_bytes());
    res.extend_from_slice(&LANG_EN_US.to_le_bytes());
    res.extend_from_slice(&0u32.to_le_bytes()); // version
    res.extend_from_slice(&0u32.to_le_bytes()); // characteristics
    res.extend_from_slice(data);
    while res.len() % 4 != 0 {
        res.push(0);
    }
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }

    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico is missing");
    assert!(ico.len() >= 6 && u16_at(&ico, 2) == 1, "assets/icon.ico is not an icon file");
    let count = u16_at(&ico, 4) as usize;

    // Empty leading resource required by the .res format.
    let mut res = vec![0u8; 0];
    res.extend_from_slice(&0u32.to_le_bytes());
    res.extend_from_slice(&32u32.to_le_bytes());
    res.extend_from_slice(&[0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
    res.extend_from_slice(&[0u8; 16]);

    // One RT_ICON per image, then a RT_GROUP_ICON that lists them.
    let mut group = Vec::new();
    group.extend_from_slice(&0u16.to_le_bytes());
    group.extend_from_slice(&1u16.to_le_bytes());
    group.extend_from_slice(&(count as u16).to_le_bytes());
    for n in 0..count {
        let e = 6 + n * 16;
        let size = u32_at(&ico, e + 8) as usize;
        let offset = u32_at(&ico, e + 12) as usize;
        let icon_id = (n + 1) as u16;
        push_resource(&mut res, RT_ICON, icon_id, &ico[offset..offset + size]);
        group.extend_from_slice(&ico[e..e + 12]); // width, height, colors, reserved, planes, bits, size
        group.extend_from_slice(&icon_id.to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, 1, &group);

    let path = PathBuf::from(env::var("OUT_DIR").unwrap()).join("icon.res");
    fs::write(&path, res).unwrap();
    println!("cargo:rustc-link-arg-bins={}", path.display());
}
