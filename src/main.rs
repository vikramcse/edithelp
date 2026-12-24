// No console window behind the app on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    edithelp::update::helper_if_asked();
    // The one build.rs puts in the program.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    rune::run(edithelp::spec());
}
