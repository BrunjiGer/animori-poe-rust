fn main() {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(out.join("unique-stat-signatures.json"), b"[]").unwrap();
}
