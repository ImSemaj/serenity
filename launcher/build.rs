fn main() {
    #[cfg(windows)]
    winresource::WindowsResource::new().set_icon("../app/icon.ico").set("ProductName", "Serenity").set("FileDescription", "Serenity").compile().unwrap();
}
