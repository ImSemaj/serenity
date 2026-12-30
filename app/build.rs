//! Builds the small C++ part that talks to Qt. Only needs Qt's own tools, found through qmake.
use std::path::{Path, PathBuf};
use std::process::Command;
use std::{env, fs};

fn qmake() -> String {
    env::var("QMAKE").ok().into_iter().chain(["qmake6", "qmake-qt6", "qmake"].map(String::from)).find(|name| Command::new(name).arg("-query").output().is_ok_and(|out| out.status.success())).expect("Qt 6 is missing. On CachyOS: sudo pacman -S qt6-base qt6-declarative")
}

fn files(folder: &Path, all: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap().flatten() {
        if entry.path().is_dir() { files(&entry.path(), all) } else { all.push(entry.path()) }
    }
}

fn main() {
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let windows = env::var("CARGO_CFG_TARGET_OS").unwrap() == "windows";
    let qmake = qmake();
    let ask = |name: &str| String::from_utf8(Command::new(&qmake).args(["-query", name]).output().unwrap().stdout).unwrap().trim().to_string();
    let (headers, libs) = (ask("QT_INSTALL_HEADERS"), ask("QT_INSTALL_LIBS"));
    let tool = |name: &str| ["QT_HOST_LIBEXECS", "QT_INSTALL_LIBEXECS", "QT_HOST_BINS", "QT_INSTALL_BINS"].iter().map(|place| Path::new(&ask(place)).join(format!("{name}{}", env::consts::EXE_SUFFIX))).find(|path| path.exists()).unwrap_or_else(|| panic!("Qt’s {name} is missing"));
    let run = |command: &mut Command| assert!(command.status().unwrap().success(), "{command:?} failed");

    println!("cargo:rerun-if-changed=cpp");
    println!("cargo:rerun-if-changed=qml");
    println!("cargo:rerun-if-changed=assets");

    // Everything the screens need goes inside the program.
    let root = env::current_dir().unwrap();
    let mut inside = Vec::new();
    files(&root.join("qml"), &mut inside);
    files(&root.join("assets"), &mut inside);
    inside.sort();
    let list: String = inside.iter().map(|path| format!("<file alias=\"{}\">{}</file>", path.strip_prefix(&root).unwrap().display().to_string().replace('\\', "/"), path.display())).collect();
    fs::write(out.join("all.qrc"), format!("<RCC><qresource prefix=\"/\">{list}</qresource></RCC>")).unwrap();
    run(Command::new(tool("rcc")).args(["--name", "all", "-o"]).arg(out.join("resources.cpp")).arg(out.join("all.qrc")));
    run(Command::new(tool("moc")).arg("cpp/ui.h").arg("-o").arg(out.join("moc_ui.cpp")));

    let mut modules = vec!["Core", "Gui", "Qml", "Quick", "OpenGL", "Network"];
    if !windows {
        modules.push("DBus");
    }
    let mut build = cc::Build::new();
    build.cpp(true).std("c++17").file("cpp/ui.cpp").file(out.join("moc_ui.cpp")).file(out.join("resources.cpp")).include("cpp").include(&headers).flag_if_supported("-Wno-unused-parameter").flag_if_supported("/Zc:__cplusplus").flag_if_supported("/permissive-").flag_if_supported("/utf-8");
    for module in &modules {
        build.include(Path::new(&headers).join(format!("Qt{module}")));
        println!("cargo:rustc-link-lib=Qt6{module}");
    }
    if let Ok(folder) = env::var("MPV_INCLUDE_DIR") {
        build.include(folder);
    }
    println!("cargo:rustc-link-search=native={libs}");
    build.compile("serenity_ui");
    #[cfg(windows)]
    {
        for library in ["shell32", "user32", "gdi32", "dwmapi"] {
            println!("cargo:rustc-link-lib={library}");
        }
        println!("cargo:rerun-if-changed=icon.ico");
        winresource::WindowsResource::new().set_icon("icon.ico").set("ProductName", "Serenity (Rust)").set("FileDescription", "Serenity (Rust)").compile().unwrap();
    }
}
