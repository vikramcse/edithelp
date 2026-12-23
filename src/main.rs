// No console window behind the app on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    edithelp::update::helper_if_asked();
    rune::run(edithelp::spec());
}
