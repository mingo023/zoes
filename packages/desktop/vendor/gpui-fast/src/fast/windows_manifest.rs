// Modified by Longbridge for gpui-fast.
/// Embeds even with `windows-manifest-provided-by-host`, which gpui-kit turns on: the host it
/// means is gpui-pre, which is compiled but not linked here, so the exe would ship without
/// Common Controls v6 (`TaskDialogIndirect`) and PerMonitorV2 DPI.
pub fn embed_resource_unless_host_provides_it() {
    let resource_dir = std::path::Path::new("resources/windows");
    let manifest = resource_dir.join("gpui.manifest.xml");
    let rc_file = resource_dir.join("gpui.rc");
    println!("cargo:rerun-if-changed={}", manifest.display());
    println!("cargo:rerun-if-changed={}", rc_file.display());
    embed_resource::compile(rc_file, embed_resource::ParamsIncludeDirs([resource_dir]))
        .manifest_required()
        .unwrap();
}
