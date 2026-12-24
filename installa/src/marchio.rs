//! Icona, dati di versione e manifesto dentro un eseguibile già compilato.
use std::path::Path;
use windows::Win32::System::LibraryLoader::*;
use windows::core::*;

const MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0"><trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo><compatibility xmlns="urn:schemas-microsoft-com:compatibility.v1"><application><supportedOS Id="{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}"/></application></compatibility></assembly>"#;

/// `manifest`: solo per i programmi nostri, l'avviatore di Chromium ha già il suo.
pub fn brand(exe: &Path, version: &str, about: &str, manifest: bool) -> Result<()> {
    let ico = include_bytes!("../../assets/ruprox.ico");
    let n = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    let id = |i: usize| PCWSTR(i as *const u16);
    unsafe {
        let h = BeginUpdateResourceW(&HSTRING::from(exe), false)?;
        let put = |kind: usize, name: usize, lang: u16, b: &[u8]| UpdateResourceW(h, id(kind), id(name), lang, Some(b.as_ptr() as _), b.len() as u32);
        let mut group = ico[..6].to_vec();
        for i in 0..n {
            let e = &ico[6 + i * 16..22 + i * 16];
            let (len, at) = (u32::from_le_bytes(e[8..12].try_into().unwrap()) as usize, u32::from_le_bytes(e[12..16].try_into().unwrap()) as usize);
            put(3, 100 + i, 0, &ico[at..at + len])?;
            group.extend_from_slice(&e[..12]);
            group.extend_from_slice(&(100 + i as u16).to_le_bytes());
        }
        // Windows mostra il gruppo di icone con il numero più basso.
        put(14, 1, 0, &group)?;
        put(16, 1, 0x410, &info(version, about, &exe.file_name().unwrap_or_default().to_string_lossy()))?;
        if manifest { put(24, 1, 0, MANIFEST.as_bytes())? }
        EndUpdateResourceW(h, false)
    }
}
fn info(ver: &str, about: &str, file: &str) -> Vec<u8> {
    fn block(key: &str, value: &[u8], text: bool, kids: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0u8; 6];
        b.extend(key.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
        while b.len() % 4 != 0 { b.push(0) }
        b.extend_from_slice(value);
        for k in kids { while b.len() % 4 != 0 { b.push(0) } b.extend_from_slice(k) }
        let vl = if text { value.len() / 2 } else { value.len() } as u16;
        let len = b.len() as u16;
        b[0..2].copy_from_slice(&len.to_le_bytes());
        b[2..4].copy_from_slice(&vl.to_le_bytes());
        b[4..6].copy_from_slice(&(text as u16).to_le_bytes());
        b
    }
    let v: Vec<u32> = ver.split('.').map(|x| x.parse().unwrap_or(0)).collect();
    let (hi, lo) = (v[0] << 16 | v[1], v[2] << 16);
    let fixed: Vec<u8> = [0xfeef04bdu32, 0x10000, hi, lo, hi, lo, 0x3f, 0, 0x40004, 1, 0, 0, 0].iter().flat_map(|x| x.to_le_bytes()).collect();
    let s = |k: &str, t: &str| block(k, &t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect::<Vec<u8>>(), true, &[]);
    let table = block("041004b0", &[], true, &[s("FileDescription", about), s("ProductName", "RuProx"), s("CompanyName", "Gabriel (gabrielstudio.dev)"), s("LegalCopyright", "© 2026 Gabriel, gabrielstudio.dev"), s("FileVersion", ver), s("ProductVersion", ver), s("OriginalFilename", file)]);
    block("VS_VERSION_INFO", &fixed, false, &[block("StringFileInfo", &[], true, &[table]), block("VarFileInfo", &[], true, &[block("Translation", &[0x10, 0x04, 0xb0, 0x04], false, &[])])])
}
