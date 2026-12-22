fn main() {
    println!("cargo:rerun-if-changed=ui");
    println!("cargo:rerun-if-changed=build.rs");
    #[cfg(feature = "app")]
    tauri_build::build()
}
