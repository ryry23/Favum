fn main() {
    println!("cargo:rerun-if-changed=assets/pixhive.rc");
    println!("cargo:rerun-if-changed=assets/pixhive.ico");
    println!("cargo:rerun-if-changed=assets/pixhive.manifest");
    let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR");
    let object = std::path::Path::new(&out_dir).join("pixhive_res.o");
    let status = std::process::Command::new("windres")
        .current_dir("assets")
        .args(["-O", "coff", "-i", "pixhive.rc", "-o"])
        .arg(&object)
        .status()
        .expect("windres がありません。build.ps1 か verify.ps1 からビルドしてください");
    if !status.success() {
        panic!("windres がアイコンとマニフェストの埋め込みに失敗しました");
    }
    println!("cargo:rustc-link-arg={}", object.display());
}
