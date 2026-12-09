// Встраивает иконку и сведения о версии в exe (видно в проводнике и свойствах файла).
// Иконка генерируется tools/make_icon.ps1.
fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico")
            .set("ProductName", "Temperaturken")
            .set("FileDescription", "Temperaturken — монитор температур");
        res.compile().expect("не удалось встроить ресурсы Windows (иконку)");
    }
}
