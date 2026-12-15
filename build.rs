//! Embeds the application icon, version information and an application
//! manifest (visual styles, DPI awareness) without `rc.exe` or any crates: it
//! writes a binary `.res` file using only `std` and hands it to the MSVC linker.

use std::env;
use std::fs;
use std::path::PathBuf;

const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
const RT_VERSION: u16 = 16;
const RT_MANIFEST: u16 = 24;
const LANG_EN_US: u16 = 0x0409;
const MEM_FLAGS: u16 = 0x1030; // MOVEABLE | PURE | DISCARDABLE

fn u16_at(d: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([d[i], d[i + 1]])
}

fn u32_at(d: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]])
}

fn pad4(v: &mut Vec<u8>) {
    while v.len() % 4 != 0 {
        v.push(0);
    }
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
    pad4(res);
}

fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16().chain(Some(0)).flat_map(|c| c.to_le_bytes()).collect()
}

/// One node of a VS_VERSIONINFO tree: header, key, value, then children.
fn block(key: &str, value_len: u16, wtype: u16, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut b = vec![0u8; 6];
    b.extend(utf16z(key));
    pad4(&mut b);
    b.extend_from_slice(value);
    for c in children {
        pad4(&mut b);
        b.extend_from_slice(c);
    }
    let len = b.len() as u16;
    b[0..2].copy_from_slice(&len.to_le_bytes());
    b[2..4].copy_from_slice(&value_len.to_le_bytes());
    b[4..6].copy_from_slice(&wtype.to_le_bytes());
    b
}

/// `app` = (file description, internal name, original file name).
fn version_info(version: &str, app: (&str, &str, &str)) -> Vec<u8> {
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap_or(0)).collect();
    let (maj, min, pat) = (parts.first().copied().unwrap_or(0), parts.get(1).copied().unwrap_or(0), parts.get(2).copied().unwrap_or(0));
    let (ms, ls) = (maj << 16 | min, pat << 16);

    let mut fixed = Vec::new();
    for v in [0xFEEF04BDu32, 0x0001_0000, ms, ls, ms, ls, 0x3F, 0, 0x0004_0004, 1, 0, 0, 0] {
        fixed.extend_from_slice(&v.to_le_bytes());
    }

    let text = |k: &str, v: &str| {
        let val = utf16z(v);
        block(k, (val.len() / 2) as u16, 1, &val, &[])
    };
    let full = format!("{maj}.{min}.{pat}.0");
    let strings = vec![
        text("CompanyName", "HellfireXD"),
        text("FileDescription", app.0),
        text("FileVersion", &full),
        text("InternalName", app.1),
        text("LegalCopyright", "Licensed under GPL-2.0"),
        text("OriginalFilename", app.2),
        text("ProductName", "StarStrings Updater"),
        text("ProductVersion", version),
    ];
    let string_table = block("040904B0", 0, 1, &[], &strings);
    let string_file_info = block("StringFileInfo", 0, 1, &[], &[string_table]);
    let translation = block("Translation", 4, 0, &[0x09, 0x04, 0xB0, 0x04], &[]);
    let var_file_info = block("VarFileInfo", 0, 1, &[], &[translation]);
    block("VS_VERSION_INFO", 52, 0, &fixed, &[string_file_info, var_file_info])
}

fn manifest(version: &str, identity: &str, description: &str) -> String {
    let parts: Vec<&str> = version.split('.').collect();
    let four = format!(
        "{}.{}.{}.0",
        parts.first().unwrap_or(&"0"),
        parts.get(1).unwrap_or(&"0"),
        parts.get(2).unwrap_or(&"0")
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <assemblyIdentity type="win32" name="{identity}" version="{four}" processorArchitecture="*"/>
  <description>{description}</description>
  <dependency>
    <dependentAssembly>
      <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
    </dependentAssembly>
  </dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3">
    <security>
      <requestedPrivileges>
        <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
      </requestedPrivileges>
    </security>
  </trustInfo>
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1">
    <application>
      <supportedOS Id="{{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}}"/>
    </application>
  </compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3">
    <windowsSettings>
      <dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true</dpiAware>
      <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">system</dpiAwareness>
      <longPathAware xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">true</longPathAware>
    </windowsSettings>
  </application>
</assembly>
"#
    )
}

/// Build a `.res` image: icon, version information and manifest.
fn build_res(ico: &[u8], version: &str, app: (&str, &str, &str), identity: &str) -> Vec<u8> {
    let count = u16_at(ico, 4) as usize;

    // Empty leading resource required by the .res format.
    let mut res = Vec::new();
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
        let size = u32_at(ico, e + 8) as usize;
        let offset = u32_at(ico, e + 12) as usize;
        let icon_id = (n + 1) as u16;
        push_resource(&mut res, RT_ICON, icon_id, &ico[offset..offset + size]);
        group.extend_from_slice(&ico[e..e + 12]); // width, height, colors, reserved, planes, bits, size
        group.extend_from_slice(&icon_id.to_le_bytes());
    }
    push_resource(&mut res, RT_GROUP_ICON, 1, &group);
    push_resource(&mut res, RT_VERSION, 1, &version_info(version, app));
    push_resource(&mut res, RT_MANIFEST, 1, manifest(version, identity, app.0).as_bytes());
    res
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc")
    {
        return;
    }
    let version = env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());

    let ico = fs::read("assets/icon.ico").expect("assets/icon.ico is missing");
    assert!(ico.len() >= 6 && u16_at(&ico, 2) == 1, "assets/icon.ico is not an icon file");

    let apps = [
        ("starstrings-updater", ("StarStrings Updater", "starstrings-updater", "starstrings-updater.exe"), "HellfireXD.StarStringsUpdater"),
        ("starstrings-setup", ("StarStrings Updater Setup", "starstrings-setup", "starstrings-setup.exe"), "HellfireXD.StarStringsSetup"),
    ];
    for (bin, app, identity) in apps {
        let path = out.join(format!("{bin}.res"));
        fs::write(&path, build_res(&ico, &version, app, identity)).unwrap();
        println!("cargo:rustc-link-arg-bin={bin}={}", path.display());
    }

    // The setup program embeds the updater built earlier in the same profile
    // directory (target/<profile>/starstrings-updater.exe). Build the updater
    // first, then `cargo build --release --features installer --bin starstrings-setup`.
    // OUT_DIR is somewhere below <profile dir>/build/.
    if let Some(profile_dir) = out.ancestors().find(|p| p.file_name().map(|n| n == "build").unwrap_or(false)).and_then(|b| b.parent()) {
        let exe = profile_dir.join("starstrings-updater.exe");
        println!("cargo:rustc-env=UPDATER_EXE={}", exe.display());
    }
}