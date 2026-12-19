//! Export the tauri-specta TypeScript bindings into
//! `apps/client/src/app/core/api/bindings.ts`.
//!
//! Run from `apps/client`:
//!
//! ```sh
//! cargo run -p streamdeck-client --example export_bindings
//! ```

fn main() {
    let manifest_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = manifest_dir.join("../src/app/core/api/bindings.ts");
    match streamdeck_client_lib::ipc::export_bindings(&out) {
        Ok(()) => println!("exported bindings to {}", out.display()),
        Err(error) => {
            eprintln!("failed to export bindings: {error}");
            std::process::exit(1);
        }
    }
}
