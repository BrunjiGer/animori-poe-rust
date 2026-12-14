fn main() {
    for name in [
        "ANIMORI_SETUP_EMBED",
        "ANIMORI_RELEASE_TAG",
        "ANIMORI_EMBED_SHA256",
    ] {
        println!("cargo:rerun-if-env-changed={name}");
    }
    let out =
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap()).join("setup_payload.rs");
    let content = if let Some(path) = std::env::var_os("ANIMORI_SETUP_EMBED") {
        let path = std::fs::canonicalize(path)
            .expect("ANIMORI_SETUP_EMBED requires an absolute readable application path");
        println!("cargo:rerun-if-changed={}", path.display());
        format!(
            "static EMBEDDED_PAYLOAD: Option<&[u8]> = Some(include_bytes!({:?}));",
            path.to_str().unwrap()
        )
    } else {
        "static EMBEDDED_PAYLOAD: Option<&[u8]> = None;".into()
    };
    std::fs::write(out, content).unwrap();
}
