//! Windows cherche d'abord les DLL à côté du programme, souvent resté dans « Téléchargements » : une fausse y passerait avant la vraie.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    // Celles du démarrage ne viennent que de System32…
    println!("cargo:rustc-link-arg-bins=/DEPENDENTLOADFLAG:0x800");
    // … mais celles-ci en tirent d'autres, cherchées à l'ancienne : elles attendent `window::only_windows_dlls`.
    for dll in ["opengl32", "xinput1_4", "setupapi", "winusb", "advapi32"] {
        println!("cargo:rustc-link-arg-bins=/DELAYLOAD:{dll}.dll");
    }
    println!("cargo:rustc-link-arg-bins=delayimp.lib");
}
