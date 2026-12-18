//! Bake the release version into the binary so the About page and the update
//! check compare against the package the person is actually running. The
//! release workflow sets `RUSTAPI_VERSION` to the tag's number (for example
//! `1.0.13`); a local build keeps the version from `Cargo.toml`.

fn main() {
    println!("cargo:rerun-if-env-changed=RUSTAPI_VERSION");
    let version = std::env::var("RUSTAPI_VERSION")
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").expect("Cargo.toml has a version"));
    println!("cargo:rustc-env=RUSTAPI_BUILD_VERSION={}", version.trim());
}
