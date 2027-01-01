//! Is everything there? Reads every byte of the versions that are in use, which the hook has no time for.
use crate::{facts, hook, store, wire};
use std::fs;
use std::path::Path;

pub fn look(project: &Path, dw: &Path, repair: bool) -> (String, i32) {
    let (mut lines, mut bad) = (Vec::new(), 0);
    let mut tell = |fine: bool, text: String| {
        bad += u32::from(!fine);
        lines.push(format!("{} {text}", if fine { "OK  " } else { "FAIL" }));
    };
    if repair {
        match fix(project, dw) {
            Ok(done) => tell(true, done),
            Err(why) => tell(false, format!("修不好：{why}")),
        }
    }
    match store::pointer(dw) {
        Ok(p) => {
            tell(true, store::describe(dw));
            for version in [Some(p.version), p.before].into_iter().flatten() {
                let home = store::home(dw, &version);
                match store::listing(&home).map(|l| store::damaged(&home, &l)) {
                    Some(d) if d.is_empty() => tell(true, format!("{version} 每個檔都對")),
                    Some(d) => tell(false, format!("{version} 少了或壞了 {} 個檔：{}", d.len(), d.join("、"))),
                    None => tell(false, format!("{version} 的檔案清單不見或壞了")),
                }
            }
        }
        Err(why) => tell(false, why.into()),
    }
    let exe = source(dw);
    let off: Vec<String> = store::starter(dw, &exe, project).into_iter().filter(|(p, t)| !fs::read(p).is_ok_and(|b| b == *t))
        .map(|(p, _)| p.strip_prefix(dw).unwrap_or(&p).display().to_string()).collect();
    tell(off.is_empty(), if off.is_empty() { "小腳本和短清單都對".into() } else { format!("小腳本或短清單少了或不一樣：{}", off.join("、")) });
    let known = wire::known(dw);
    tell(!known.is_empty(), format!("有檢查表的平台 {} 個", known.len()));
    for (platform, checks) in known {
        tell(wire::twice(dw, platform), format!("{} 的檢查表和備份一樣", platform.name()));
        let want: Vec<&String> = checks.iter().filter(|(_, c)| c.get("was").is_some()).map(|(n, _)| n).collect();
        match wire::called(platform, project) {
            Ok(have) if want.iter().all(|n| have.contains(n)) => tell(true, format!("{} 的 {} 條掛鉤都接著", platform.name(), want.len())),
            Ok(have) => tell(false, format!("{} 有 {} 條檢查，設定裡只接了 {} 條", platform.name(), want.len(), have.len())),
            Err(why) => tell(false, format!("{}：{why}；裝 dw 之前的那份在 {}", platform.name(), dw.join("before").display())),
        }
    }
    tell(hook::find_python("python").is_some(), "Python（7.0.0 做完之前，檢查還要用它）".into());
    lines.push(format!("     沒有人查過的動作 {} 個（DIRECTOR/dw/not_checked.txt）", facts::count(dw)));
    lines.push("     dw 自己的規則還沒做，現在全部由 6.2.0 的檢查判斷".into());
    lines.push(if bad == 0 { "DW_DOCTOR: OK".into() } else { format!("DW_DOCTOR: BROKEN {bad}{}", if repair { "" } else { "｜修：同一行加 --repair" }) });
    (lines.join("\n"), i32::from(bad > 0))
}

/// The dw of the version in use.
fn source(dw: &Path) -> std::path::PathBuf {
    store::pointer(dw).map(|p| store::home(dw, &p.version).join(store::EXE)).unwrap_or_default()
}

fn fix(project: &Path, dw: &Path) -> Result<String, String> {
    let mut done = Vec::new();
    let mut versions = Vec::new();
    for entry in fs::read_dir(dw.join("versions")).map_err(|e| format!("{}：{e}", dw.join("versions").display()))?.flatten() {
        if let Some(name) = entry.file_name().to_str().and_then(store::version_name) {
            versions.push((entry.metadata().and_then(|m| m.created().or_else(|_| m.modified())).ok(), name));
        }
    }
    versions.sort();
    let mut hurt = None;
    for (_, version) in &versions {
        match store::kept_listing(dw, version).and_then(|l| store::mend(dw, &store::home(dw, version), &l)) {
            Ok(files) if files.is_empty() => {}
            Ok(files) => done.push(format!("{version} 補回 {} 個檔", files.len())),
            Err(why) => hurt = Some(why), // the others are mended all the same
        }
    }
    if store::pointer(dw).is_err() {
        let newest = versions.pop().map(|v| v.1).ok_or("一個版本都沒有")?;
        store::point_at(dw, &newest, versions.pop().map(|v| v.1))?;
        done.push(format!("指標重寫，指到最後裝的 {newest}"));
    }
    for (path, text) in store::starter(dw, &source(dw), project) {
        store::put_if_other(&path, &text)?;
    }
    wire::mend(dw)?;
    wire::on(project, dw)?;
    match hurt {
        Some(why) => Err(why),
        None => Ok(if done.is_empty() { "沒有要修的".into() } else { format!("修好：{}", done.join("；")) }),
    }
}
