use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=winmm_exports_ref.txt");
    println!("cargo:rerun-if-changed=src/x64.s");
    if env::var("TARGET").as_deref() != Ok("x86_64-pc-windows-msvc") {
        return;
    }

    let reference = fs::read_to_string("winmm_exports_ref.txt").expect("read WinMM exports");
    let names: Vec<_> = reference
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|line| line.split(';').next().unwrap_or_default().trim())
        .filter(|line| !line.is_empty() && *line != "EXPORTS")
        .collect();
    assert_eq!(names.len(), 180, "expected 180 named WinMM exports");
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
    assert!(names
        .iter()
        .all(|name| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')));
    assert_eq!(names[29], "mciExecute");

    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR"));
    let mut def = String::from("LIBRARY winmm\nEXPORTS\n");
    let mut asm = String::from(".text\n");
    let mut table = String::from(".data\n.p2align 3\n.globl tau_winmm_slots\ntau_winmm_slots:\n");
    let mut rust = String::from("const EXPORTS: [&[u8]; 180] = [\n");
    for (slot, name) in names.iter().enumerate() {
        let ordinal = match slot {
            0..29 => slot + 4,
            29 => 3, // mciExecute precedes the alphabetical group by ordinal.
            _ => slot + 3,
        };
        def.push_str(&format!("    {name}=tau_export_{slot} @{ordinal}\n"));
        rust.push_str(&format!("    b\"{name}\\0\",\n"));
    }
    def.push_str("    tau_export_180 @2 NONAME\n");
    rust.push_str("];\n");
    for slot in 0..=names.len() {
        let offset = slot * 8;
        asm.push_str(&format!(
            ".globl tau_export_{slot}\ntau_export_{slot}:\n    jmp qword ptr [rip + tau_winmm_slots + {offset}]\n\
             .Ltau_cold_{slot}:\n    mov r10d, {slot}\n    jmp tau_winmm_cold\n"
        ));
        table.push_str(&format!("    .quad .Ltau_cold_{slot}\n"));
    }
    asm.push_str(&table);
    fs::write(out.join("winmm.def"), def).expect("write export definitions");
    fs::write(out.join("exports.s"), asm).expect("write WinMM stubs");
    fs::write(out.join("exports.rs"), rust).expect("write export names");
    println!(
        "cargo:rustc-cdylib-link-arg=/DEF:{}",
        out.join("winmm.def").display()
    );
}
