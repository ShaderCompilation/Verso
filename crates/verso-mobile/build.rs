#[path = "../verso-core/i18n_build.rs"]
mod i18n_build;

fn main() {
    println!("cargo:rerun-if-env-changed=CARGO_FEATURE_FIXTURE_LOCALE");
    if std::env::var_os("CARGO_FEATURE_FIXTURE_LOCALE").is_some() {
        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/es.ftl");
        i18n_build::embed_locales_with(&[("es", fixture)]);
    } else {
        i18n_build::embed_locales();
    }
}
