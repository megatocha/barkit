//! Puts the icon, the version and the manifest into the exe. Call it from `build.rs`.
//!
//! Usually rc.exe from the Windows SDK does this. No SDK is needed here: the script writes a COFF object
//! file with a .rsrc section by itself, and the linker takes it like any other.

use std::path::PathBuf;

const RT_ICON: u32 = 3;
const RT_GROUP_ICON: u32 = 14;
const RT_VERSION: u32 = 16;
const RT_MANIFEST: u32 = 24;
const ENGLISH: u32 = 0x0409;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
  <compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application>
    <supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/>
  </application></compatibility>
  <application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings>
    <dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness>
    <activeCodePage xmlns="http://schemas.microsoft.com/SMI/2019/WindowsSettings">UTF-8</activeCodePage>
  </windowsSettings></application>
  <dependency><dependentAssembly>
    <assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0"
      processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/>
  </dependentAssembly></dependency>
  <trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges>
    <requestedExecutionLevel level="asInvoker" uiAccess="false"/>
  </requestedPrivileges></security></trustInfo>
</assembly>"#;

struct Resource {
    kind: u32,
    id: u32,
    data: Vec<u8>,
}

/// `name` is what Task Manager and the list of startup apps show.
pub fn embed(ico: &str, name: &str) {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={ico}");
    let mut resources = icon(&std::fs::read(ico).expect("the icon"));
    resources.push(Resource { kind: RT_VERSION, id: 1, data: version(name) });
    resources.push(Resource { kind: RT_MANIFEST, id: 1, data: MANIFEST.into() });
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("resources.o");
    std::fs::write(&out, object(&resources)).unwrap();
    println!("cargo:rustc-link-arg-bins={}", out.display());
    // The linker writes the time of the build into the exe. Without it anybody can build the same file, byte for byte.
    println!("cargo:rustc-link-arg-bins=--no-insert-timestamp");
    // Without the manifest Windows refuses a transparent child window, so the examples need it too.
    println!("cargo:rustc-link-arg-examples={}", out.display());
}

/// Splits the ico into separate pictures and the list that refers to them.
fn icon(ico: &[u8]) -> Vec<Resource> {
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let mut group = ico[..6].to_vec();
    let mut out = Vec::new();
    for i in 0..count {
        let entry = &ico[6 + i * 16..][..16];
        let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let id = i as u32 + 1;
        group.extend(&entry[..12]);
        group.extend((id as u16).to_le_bytes());
        out.push(Resource { kind: RT_ICON, id, data: ico[offset..offset + size].to_vec() });
    }
    out.push(Resource { kind: RT_GROUP_ICON, id: 1, data: group });
    out
}

fn version(name: &str) -> Vec<u8> {
    let number = |part| std::env::var(part).unwrap().parse::<u32>().unwrap();
    let (major, minor, patch) =
        (number("CARGO_PKG_VERSION_MAJOR"), number("CARGO_PKG_VERSION_MINOR"), number("CARGO_PKG_VERSION_PATCH"));
    let mut fixed = Vec::new();
    for v in [
        0xFEEF04BD,
        0x10000,
        major << 16 | minor,
        patch << 16,
        major << 16 | minor,
        patch << 16,
        0x3F,
        0,
        0x40004,
        1,
        0,
        0,
        0,
    ] {
        fixed.extend(v.to_le_bytes());
    }
    let text = std::env::var("CARGO_PKG_VERSION").unwrap();
    // Task Manager and the list of startup apps show FileDescription.
    let strings: Vec<u8> = [
        ("FileDescription", name),
        ("ProductName", name),
        ("InternalName", name),
        ("OriginalFilename", &format!("{name}.exe")),
        ("FileVersion", &text),
        ("ProductVersion", &text),
    ]
    .iter()
    .fold(Vec::new(), |all, (key, value)| join(all, block(key, true, &wide(value), &[])));
    let table = block("040904B0", true, &[], &strings);
    let info = block("StringFileInfo", true, &[], &table);
    let translation = block("Translation", false, &[0x09, 0x04, 0xB0, 0x04], &[]);
    let var = block("VarFileInfo", true, &[], &translation);
    block("VS_VERSION_INFO", false, &fixed, &join(info, var))
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

fn align(mut data: Vec<u8>, to: usize) -> Vec<u8> {
    data.resize(data.len().next_multiple_of(to), 0);
    data
}

fn join(first: Vec<u8>, second: Vec<u8>) -> Vec<u8> {
    let mut out = align(first, 4);
    out.extend(second);
    out
}

/// A VERSIONINFO node: length, value size, type, name, value, nested nodes.
fn block(key: &str, text: bool, value: &[u8], children: &[u8]) -> Vec<u8> {
    let length = if text { value.len() / 2 } else { value.len() };
    let mut out = vec![0, 0];
    out.extend((length as u16).to_le_bytes());
    out.extend((text as u16).to_le_bytes());
    out.extend(wide(key));
    out = align(out, 4);
    out.extend(value);
    if !children.is_empty() {
        out = join(out, children.to_vec());
    }
    let total = out.len() as u16;
    out[..2].copy_from_slice(&total.to_le_bytes());
    out
}

/// The resource tree (type, id, language) and the data in one section of an object file.
fn object(resources: &[Resource]) -> Vec<u8> {
    let mut kinds: Vec<u32> = resources.iter().map(|r| r.kind).collect();
    kinds.sort();
    kinds.dedup();
    let of = |kind: u32| {
        let mut list: Vec<&Resource> = resources.iter().filter(|r| r.kind == kind).collect();
        list.sort_by_key(|r| r.id);
        list
    };
    const DIR: usize = 16;
    const ENTRY: usize = 8;
    const LEAF: usize = 16;
    let names_at = DIR + ENTRY * kinds.len();
    let langs_at = names_at + kinds.len() * DIR + resources.len() * ENTRY;
    let leaves_at = langs_at + resources.len() * (DIR + ENTRY);
    let data_at = leaves_at + resources.len() * LEAF;

    let dir = |count: usize| {
        let mut d = vec![0u8; 14];
        d.extend((count as u16).to_le_bytes());
        d
    };
    let entry = |id: u32, offset: usize, is_dir: bool| {
        let mut e = id.to_le_bytes().to_vec();
        e.extend((offset as u32 | (is_dir as u32) << 31).to_le_bytes());
        e
    };

    let (mut root, mut names, mut langs, mut leaves, mut data) =
        (dir(kinds.len()), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let mut relocations = Vec::new();
    let mut index = 0;
    for kind in &kinds {
        let list = of(*kind);
        root.extend(entry(*kind, names_at + names.len(), true));
        names.extend(dir(list.len()));
        for r in list {
            names.extend(entry(r.id, langs_at + index * (DIR + ENTRY), true));
            langs.extend(dir(1));
            langs.extend(entry(ENGLISH, leaves_at + index * LEAF, false));
            // Only the linker knows the address of the data, hence the relocation.
            relocations.push((leaves_at + index * LEAF) as u32);
            leaves.extend(((data_at + data.len()) as u32).to_le_bytes());
            leaves.extend((r.data.len() as u32).to_le_bytes());
            leaves.extend([0u8; 8]);
            data = align([data, r.data.clone()].concat(), 8);
            index += 1;
        }
    }
    let section = [root, names, langs, leaves, data].concat();

    let relocations_at = 20 + 40 + section.len();
    let symbols_at = relocations_at + relocations.len() * 10;
    let mut out = Vec::new();
    out.extend(0x8664u16.to_le_bytes()); // x86-64
    out.extend(1u16.to_le_bytes()); // sections
    out.extend(0u32.to_le_bytes());
    out.extend((symbols_at as u32).to_le_bytes());
    out.extend(1u32.to_le_bytes()); // symbols
    out.extend(0u32.to_le_bytes());

    out.extend(b".rsrc\0\0\0");
    out.extend([0u8; 8]);
    out.extend((section.len() as u32).to_le_bytes());
    out.extend(60u32.to_le_bytes());
    out.extend((relocations_at as u32).to_le_bytes());
    out.extend(0u32.to_le_bytes());
    out.extend((relocations.len() as u16).to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend(0x4030_0040u32.to_le_bytes()); // data, read, align 4

    out.extend(section);
    for at in relocations {
        out.extend(at.to_le_bytes());
        out.extend(0u32.to_le_bytes());
        out.extend(3u16.to_le_bytes()); // address relative to the start of the image
    }
    out.extend(b".rsrc\0\0\0");
    out.extend(0u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out.extend([3, 0]); // static
    out.extend(4u32.to_le_bytes()); // empty string table
    out
}
