//! 规则预设自动发现：扫描仓库根的 `data/rules/*.toml`，生成编译期内嵌的预设列表。
//!
//! 新增规则 = 往 `data/rules/` 放一个 `.toml` 文件，不需要改任何 Rust 代码；
//! `data/rules/*.toml` 是规则的唯一数据源（番值 / 门槛 / 鸡豆 / 展示信息都在预设里）。

use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("缺少 CARGO_MANIFEST_DIR"));
    let rules_dir = manifest_dir
        .join("..")
        .join("..")
        .join("data")
        .join("rules");
    println!("cargo:rerun-if-changed={}", rules_dir.display());

    let mut files: Vec<PathBuf> = fs::read_dir(&rules_dir)
        .unwrap_or_else(|e| panic!("读取规则预设目录失败 {}: {e}", rules_dir.display()))
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|ext| ext == "toml"))
        .collect();
    files.sort();

    let mut generated = String::new();
    generated.push_str("// 由 build.rs 自动生成：data/rules/*.toml 全部预设在编译期内嵌。\n");
    generated.push_str("pub const BUILTIN_PRESET_FILES: &[&str] = &[\n");
    for file in &files {
        let abs = fs::canonicalize(file)
            .unwrap_or_else(|e| panic!("规则预设路径无法解析 {}: {e}", file.display()));
        let path_str = abs.to_str().expect("规则预设路径必须是 UTF-8");
        println!("cargo:rerun-if-changed={}", abs.display());
        generated.push_str(&format!("    include_str!({:?}),\n", path_str));
    }
    generated.push_str("];\n");

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("缺少 OUT_DIR"));
    fs::write(out_dir.join("rules_presets.rs"), generated).expect("写入规则预设清单失败");
}
