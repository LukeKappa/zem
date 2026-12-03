fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // GPUI's unoptimized dev builds exceed Windows' 1 MB default main-thread stack.
        println!("cargo:rustc-link-arg=/STACK:8388608");
    }
}
