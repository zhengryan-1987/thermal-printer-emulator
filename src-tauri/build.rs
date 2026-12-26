fn main() {
    // Listing the app commands makes each one need an explicit `allow-*` permission in
    // capabilities/, instead of being callable by default from every window.
    tauri_build::try_build(tauri_build::Attributes::new().app_manifest(
        tauri_build::AppManifest::new().commands(&[
            "app_locale",
            "get_receipts",
            "get_receipt",
            "get_listener_status",
            "get_settings",
            "test_push",
            "takeaway_status",
            "get_takeaways",
            "get_lan_address",
            "print_test_receipt",
            "clear_receipts",
            "list_printers",
            "test_local_printer",
            "print_order",
            "bitable_status",
            "configure_bitable",
            "export_receipt",
            "set_unseen",
            "quit_app",
            "open_repository",
            "get_update",
            "install_update",
            "open_release_page",
            "get_receipt_commands",
            "set_settings",
        ]),
    ))
    .expect("failed to run tauri-build");
}
