fn main() {
    // 图标在构建时嵌入二进制（macOS 程序坞图标来自这里），改动后需要触发重新构建
    println!("cargo:rerun-if-changed=icons/icon.icns");
    println!("cargo:rerun-if-changed=icons/icon.png");
    tauri_build::build()
}
