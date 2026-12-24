//! Mac: links one small library from Apple's compiler that the network runner needs and Rust leaves
//! out. Windows: puts the icon and the version inside the program, which is where Windows looks.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("macos") => {
            let out = std::process::Command::new("cc").arg("--print-resource-dir").output().expect("Apple's command line tools are needed to build");
            let dir = String::from_utf8_lossy(&out.stdout).trim().to_owned();
            println!("cargo:rustc-link-search=native={dir}/lib/darwin");
            println!("cargo:rustc-link-lib=static=clang_rt.osx");
        }
        Ok("windows") => {
            use rune_update::win_install::resources::{Resources, embed};
            let (icon, manifest) = ("assets/win/icon.ico".as_ref(), "assets/win/app.manifest".as_ref());
            embed(&Resources::new(icon, manifest, "edithelp.exe", env!("CARGO_PKG_VERSION")).names("Edithelp", "Edithelp", "Edithelp")).expect("the Windows icon");
        }
        _ => {}
    }
}
