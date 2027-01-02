fn main() {
    println!("cargo:rerun-if-env-changed=MPV_LIB_DIR");
    // On Windows there is no pkg-config, so the folder with the mpv library is given by hand.
    if let Ok(folder) = std::env::var("MPV_LIB_DIR") {
        println!("cargo:rustc-link-search=native={folder}");
        println!("cargo:rustc-link-lib=mpv");
    } else {
        pkg_config::Config::new().atleast_version("2.0").probe("mpv").expect("libmpv is missing. On CachyOS: sudo pacman -S mpv");
    }
}
