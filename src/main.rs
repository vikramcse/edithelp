// No console window behind the app on Windows.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    edithelp::update::helper_if_asked();
    // The one build.rs puts in the program.
    #[cfg(windows)]
    rune::set_app_icon_resource(1);
    if std::env::args().nth(1).as_deref() == Some("mcp") { return edithelp::mcp::run(); }
    // The Mac's window buttons sit in the middle of the top bar.
    let frame = rune::Chrome { traffic_lights: Some((16.0, 22.0)), ..rune::Chrome::DEFAULT };
    rune::App::new(edithelp::spec()).chrome(frame).run();
}
