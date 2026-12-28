// Embeds the Windows manifest (res/app.manifest: per-monitor DPI v2, long
// paths), the app icon, and what Windows shows as the program's details.
fn main() {
    pack_languages();
    println!("cargo:rerun-if-changed=res/app.manifest");
    println!("cargo:rerun-if-changed=res/rafiqi.ico");
    // Its DLLs come from System32 only: the setup runs in the downloads
    // folder, where anyone's DLL may lie, and asks for an administrator.
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    let store = std::env::var_os("CARGO_FEATURE_STORE").is_some();
    let arm = std::env::var("CARGO_CFG_TARGET_ARCH").is_ok_and(|a| a == "aarch64");
    embed_resource::compile(resources(store, arm), embed_resource::NONE)
        .manifest_required()
        .expect("failed to compile the resources");
}

/// The resources. The Store's package gives the app its identity, so its
/// manifest names no other package; ARM's names its processor.
fn resources(store: bool, arm: bool) -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let here = std::env::current_dir().expect("the project's folder");
    let manifest = std::fs::read_to_string("res/app.manifest").expect("app.manifest");
    let kept: Vec<&str> = manifest.lines().filter(|l| !(store && l.trim_start().starts_with("<msix "))).collect();
    assert_eq!(kept.len() + usize::from(store), manifest.lines().count(), "one <msix> line");
    let (x64, arm64) = ("processorArchitecture=\"amd64\"", "processorArchitecture=\"arm64\"");
    let text = kept.join("\n");
    assert_eq!(text.matches(x64).count(), 1, "one processor");
    let text = if arm { text.replace(x64, arm64) } else { text };
    std::fs::write(out.join("app.manifest"), text).expect("app.manifest");
    let path = |p: std::path::PathBuf| p.display().to_string().replace('\\', "/");
    let rc = format!("1 24 \"{}\"\n1 ICON \"{}\"\n{}", path(out.join("app.manifest")), path(here.join("res/rafiqi.ico")), details());
    std::fs::write(out.join("app.rc"), rc).expect("app.rc");
    out.join("app.rc")
}

/// Name, maker and version, as Properties shows them. A program without them
/// looks nameless to people, and suspicious to virus scanners.
fn details() -> String {
    let version = std::env::var("CARGO_PKG_VERSION").expect("the version");
    let number = format!("{},0", version.replace('.', ","));
    let lines: String = [
        ("CompanyName", "Thesnak"),
        ("FileDescription", "Rafiqi"),
        ("FileVersion", version.as_str()),
        ("LegalCopyright", "Copyright (c) 2026 Rover1218, Thesnak. MIT License."),
        ("ProductName", "Rafiqi"),
        ("ProductVersion", version.as_str()),
        ("Comments", "https://github.com/Thesnak/Rafiqi"),
    ]
    .iter()
    .map(|(name, value)| format!("VALUE \"{name}\", \"{value}\"\n"))
    .collect();
    // 0x40004: Windows, 1: a program. 0409 and 1200: English, in Unicode.
    format!(
        "1 VERSIONINFO\nFILEVERSION {number}\nPRODUCTVERSION {number}\nFILEOS 0x40004\nFILETYPE 1\nBEGIN\nBLOCK \"StringFileInfo\"\nBEGIN\nBLOCK \"040904b0\"\nBEGIN\n{lines}END\nEND\nBLOCK \"VarFileInfo\"\nBEGIN\nVALUE \"Translation\", 0x409, 1200\nEND\nEND\n"
    )
}

/// Packs the translations with Windows' own compression; src/i18n/pack.rs
/// unpacks them.
fn pack_languages() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    println!("cargo:rerun-if-changed=src/i18n/lang");
    for file in std::fs::read_dir("src/i18n/lang").expect("the languages") {
        let file = file.expect("a language").path();
        println!("cargo:rerun-if-changed={}", file.display());
        let text = std::fs::read(&file).expect("a language");
        let name = file.with_extension("packed");
        std::fs::write(out.join(name.file_name().expect("its name")), pack(&text)).expect("a packed language");
    }
}

#[link(name = "cabinet", kind = "raw-dylib")]
unsafe extern "system" {
    fn CreateCompressor(algorithm: u32, allocation: *const std::ffi::c_void, handle: *mut isize) -> i32;
    fn Compress(handle: isize, data: *const u8, size: usize, out: *mut u8, room: usize, written: *mut usize) -> i32;
    fn CloseCompressor(handle: isize) -> i32;
}

fn pack(data: &[u8]) -> Vec<u8> {
    const LZMS: u32 = 5;
    let (mut handle, mut size) = (0isize, 0usize);
    let mut out = vec![0u8; data.len() + 4096];
    unsafe {
        assert!(CreateCompressor(LZMS, std::ptr::null(), &mut handle) != 0, "Windows' compression");
        assert!(Compress(handle, data.as_ptr(), data.len(), out.as_mut_ptr(), out.len(), &mut size) != 0, "packing a language");
        CloseCompressor(handle);
    }
    out.truncate(size);
    out
}
