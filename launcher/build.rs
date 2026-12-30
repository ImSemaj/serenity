fn main() {
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("../app/icon.ico").set("ProductName", "Serenity (Rust)").set("FileDescription", "Serenity (Rust)").compile().unwrap();
}
