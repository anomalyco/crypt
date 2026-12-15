//! For any target but the browser the library is empty (`inbox_web_host` turns lib.rs off).

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() != Ok("wasm32") {
        println!("cargo:rustc-cfg=inbox_web_host");
    }
}
