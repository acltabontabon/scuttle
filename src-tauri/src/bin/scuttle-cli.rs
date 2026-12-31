//! Scuttle's command line, for Windows.
//!
//! An application with a window has no console there, so it can neither print
//! into the terminal it was started from nor ask anything in it. This is the
//! same code with a console and without a window. Everywhere else `scuttle`
//! itself does both, and this is not built.

fn main() {
    std::process::exit(scuttle_core::run_in_console())
}
