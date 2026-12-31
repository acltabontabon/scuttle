fn main() {
    // On Windows this also gives every test program the Common Controls v6
    // manifest, without which one that links Tauri's UI code does not start.
    // tauri-build does so since 2.8; adding another here fails to link.
    tauri_build::build()
}
