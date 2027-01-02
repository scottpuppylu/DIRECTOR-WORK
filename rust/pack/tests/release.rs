//! From fifteen packs to a release and back, with examples/fake_gh.rs for GitHub: nothing leaves this computer.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
use dw_pack::make::{File, Pack, archive, sha};
use dw_pack::{edition, out};
use serde_json::{Value, json};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const SLUG: &str = "o/n";

struct Lab {
    root: PathBuf,
    commit: String,
}

impl Drop for Lab {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.root).ok();
    }
}

impl Lab {
    fn new(name: &str) -> Lab {
        let root = std::env::temp_dir().join(format!("dw-release-{name}-{}", std::process::id()));
        fs::remove_dir_all(&root).ok();
        fs::create_dir_all(root.join("repo")).unwrap();
        fs::create_dir_all(root.join("gh")).unwrap();
        fs::write(root.join("repo/CHANGELOG.md"), "# log\n\n## 7.0.0 (2027-01-07)\n\n- the news\n\n## 6.2.0 (2027-01-02)\n\n- old\n").unwrap();
        fs::write(root.join("repo/VERSION"), "7.0.0\n").unwrap();
        let git = |words: &[&str]| {
            let done = Command::new("git").arg("-C").arg(root.join("repo")).args(["-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "core.autocrlf=false"]).args(words).output().unwrap();
            assert!(done.status.success(), "{words:?}");
            String::from_utf8(done.stdout).unwrap().trim().to_string()
        };
        git(&["init", "-q"]);
        git(&["add", "-A"]);
        git(&["commit", "-qm", "a"]);
        let lab = Lab { commit: git(&["rev-parse", "HEAD"]), root };
        for version in ["7.0.0-rc.1", "7.0.0"] {
            for id in out::EDITIONS {
                for system in out::SYSTEMS {
                    lab.one(id, version, system, |_| ());
                }
            }
        }
        let cld = json!({"v6.2.0+cld.10": {"draft": false, "first": false, "latest": false, "files": {}}, "v6.2.0+cld.11": {"draft": false, "first": false, "latest": true, "files": {}}});
        lab.state(&json!({"runs": [lab.run(8, "success"), lab.run(7, "success"), lab.run(3, "failure")], lab.slug("cld"): cld}));
        lab
    }
    fn slug(&self, id: &str) -> String {
        edition(id).unwrap().slug().unwrap().to_string()
    }
    fn run(&self, id: u64, end: &str) -> Value {
        json!({"id": id, "head_sha": self.commit, "conclusion": end})
    }
    fn state(&self, state: &Value) {
        fs::write(self.root.join("gh/state.json"), state.to_string()).unwrap();
    }
    fn now(&self) -> Value {
        serde_json::from_slice(&fs::read(self.root.join("gh/state.json")).unwrap()).unwrap()
    }
    fn calls(&self) -> String {
        fs::read_to_string(self.root.join("gh/calls.txt")).unwrap_or_default()
    }
    /// One pack as the workflow hands it over. SPOIL: what is wrong with it before its hash is taken.
    fn one(&self, id: &str, version: &str, system: &str, spoil: fn(&mut Pack)) {
        let edition = edition(id).unwrap();
        let (top, name) = (edition.top(version, system), edition.name(version));
        let to = self.root.join(format!("packs/pack-{id}-{system}/{version}"));
        fs::create_dir_all(&to).unwrap();
        let mut pack = Pack::new();
        let long = format!("tools/{}/{}", "a".repeat(60), "b".repeat(60));
        pack.insert("dw".into(), File { bytes: format!("{id} {system}").into_bytes(), runs: true });
        pack.insert(long, File { bytes: vec![7; 1300], runs: false });
        let mut list = format!("pack\t{id}\t{name}\t{}+other\n", self.commit);
        for (n, f) in &pack {
            list += &format!("{}\t{}\t{n}\n", f.bytes.len(), sha(&f.bytes));
        }
        list += &format!("{}\t-\tend\n", pack.len());
        pack.insert("PACK".into(), File { bytes: list.into_bytes(), runs: false });
        spoil(&mut pack);
        let bytes = archive(&top, &pack).unwrap();
        let sum = sha(&bytes);
        fs::write(to.join(format!("{top}.tar.gz")), bytes).unwrap();
        fs::write(to.join(format!("{top}.tar.gz.sha256")), format!("{sum}  {top}.tar.gz\n")).unwrap();
        fs::write(to.join(format!("INSTALL-{system}.md")), format!("# head\n```\ncurl {sum}\n```\n")).unwrap();
    }
    fn say(&self, words: &[&str]) -> (i32, String) {
        let exe = Path::new(env!("CARGO_BIN_EXE_dw-pack"));
        let gh = exe.with_file_name("examples").join(format!("fake_gh{}", std::env::consts::EXE_SUFFIX));
        let done = Command::new(exe).args(words).arg("--repo").arg(self.root.join("repo")).current_dir(&self.root).env("DW_PACK_GH", gh).env("FAKE_GH", self.root.join("gh")).output().unwrap();
        (done.status.code().unwrap(), String::from_utf8_lossy(&done.stdout).into_owned() + &String::from_utf8_lossy(&done.stderr))
    }
    fn ok(&self, words: &[&str]) -> String {
        let (code, said) = self.say(words);
        assert_eq!(code, 0, "{words:?}: {said}");
        said
    }
    fn no(&self, words: &[&str], why: &str) {
        let (code, said) = self.say(words);
        assert!(code == 1 && said.contains(why), "{words:?}: {code} {said}");
    }
    fn sums(&self, version: &str) -> String {
        self.ok(&["sums", "--packs", "packs", "--slug", SLUG, "--version", version, "--out", version])
    }
    fn whole(&self, version: &str) {
        self.sums(version);
        for id in out::EDITIONS {
            self.ok(&["notes", "--edition", id, "--version", version, "--out", version]);
        }
    }
}

fn publish(version: &str) -> [&str; 8] {
    ["publish", "--edition", "cld", "--version", version, "--out", version, "--execute"]
}

#[test]
fn has_this_commit_passed() {
    let lab = Lab::new("checked");
    let ask = ["checked", "--slug", SLUG];
    assert!(lab.ok(&ask).contains("run 7,"), "the first one has the packs");
    assert!(lab.calls().contains(&format!("head_sha={}", lab.commit)));
    let other = json!({"id": 1, "head_sha": "0".repeat(40), "conclusion": "success"});
    for runs in [json!([]), json!([other]), json!([lab.run(1, "failure")]), json!([lab.run(1, "cancelled")])] {
        lab.state(&json!({"runs": runs}));
        lab.no(&ask, "has not passed");
        lab.no(&["sums", "--packs", "packs", "--slug", SLUG, "--version", "7.0.0", "--out", "x"], "has not passed");
        assert!(!lab.root.join("x").exists());
    }
    fs::write(lab.root.join("gh/stop.txt"), (lab.calls().lines().count() + 1).to_string()).unwrap();
    lab.no(&ask, "the line is down");
}

#[test]
fn fifteen_packs_or_none() {
    let lab = Lab::new("sums");
    let said = lab.sums("7.0.0");
    assert_eq!(said.lines().filter(|l| l.ends_with(".tar.gz")).count(), 15, "{said}");
    let at = lab.root.join("7.0.0/agy");
    let sums = fs::read_to_string(at.join("SHA256SUMS")).unwrap();
    for line in sums.lines() {
        let (sum, name) = line.split_once("  ").unwrap();
        assert_eq!(sha(&fs::read(at.join(name)).unwrap()), sum);
    }
    assert_eq!(fs::read_dir(&at).unwrap().count(), 7);
    let words = |out: &'static str| ["sums", "--packs", "packs", "--slug", SLUG, "--version", "7.0.0", "--out", out];
    lab.no(&words("7.0.0"), "is there already");
    lab.no(&["sums", "--packs", "packs", "--slug", SLUG, "--version", "7.0.0+cld.1", "--out", "x"], "is no version");
    let folder = lab.root.join("packs/pack-dsh-mac-arm64/7.0.0");
    let top = "dw-7.0.0-dsh-mac-arm64.tar.gz";
    let good = |lab: &Lab| lab.one("dsh", "7.0.0", "mac-arm64", |_| ());
    let bad = |why: &str| {
        lab.no(&words("x"), why);
        assert!(!lab.root.join("x").exists(), "{why}: nothing is written");
        good(&lab);
    };
    fs::remove_file(folder.join(top)).unwrap();
    bad("0 of them");
    fs::create_dir_all(lab.root.join("packs/again")).unwrap();
    fs::copy(folder.join(top), lab.root.join("packs/again").join(top)).unwrap();
    bad("2 of them");
    fs::remove_file(lab.root.join("packs/again").join(top)).unwrap();
    fs::write(folder.join(top), "x").unwrap();
    bad("is not the file it was");
    fs::write(folder.join("INSTALL-mac-arm64.md"), "curl").unwrap();
    bad("another hash");
    type Spoil = (fn(&mut Pack), &'static str);
    fn change(p: &mut Pack, with: fn(String) -> String) {
        let text = String::from_utf8(p["PACK"].bytes.clone()).unwrap();
        p.get_mut("PACK").unwrap().bytes = with(text).into_bytes();
    }
    let all: [Spoil; 8] = [
        (|p| drop(p.remove("PACK")), "no PACK"),
        (|p| p.get_mut("dw").unwrap().bytes.push(1), "dw is not as its PACK says"),
        (|p| drop(p.insert("more".into(), File { bytes: vec![1], runs: false })), "not the same"),
        (|p| change(p, |t| t.replace("\t-\tend\n", "")), "is not as its PACK says"),
        (|p| change(p, |t| t.replace("2\t-\tend\n", "")), "not the same"),
        (|p| change(p, |t| t.replace("\tdsh\t", "\tcdx\t")), "is cdx"),
        (|p| change(p, |t| t.replace("7.0.0+dsh", "7.0.1+dsh")), "7.0.1+dsh"),
        (|p| change(p, |t| { let c = t.split(['\t', '+']).nth(4).unwrap().to_string(); t.replace(&c, &"1".repeat(40)) }), "of 1111"),
    ];
    for (spoil, why) in all {
        lab.one("dsh", "7.0.0", "mac-arm64", spoil);
        bad(why);
    }
    lab.ok(&words("x"));
}

#[test]
fn what_stands_on_the_page() {
    let lab = Lab::new("notes");
    let words = |version: &'static str| ["notes", "--edition", "cld", "--version", version, "--out", version];
    lab.no(&words("7.0.0"), "First: dw-pack sums");
    lab.sums("7.0.0-rc.1");
    lab.ok(&words("7.0.0-rc.1"));
    let page = fs::read_to_string(lab.root.join("7.0.0-rc.1/cld/NOTES.md")).unwrap();
    assert!(page.starts_with("- the news\n") && !page.contains("- old") && page.contains(&lab.commit), "{page}");
    for line in fs::read_to_string(lab.root.join("7.0.0-rc.1/cld/SHA256SUMS")).unwrap().lines() {
        assert!(page.contains(line) && page.contains(&format!("curl {}", &line[..64])), "{line}");
    }
    lab.no(&["notes", "--edition", "cld", "--version", "7.1.0", "--out", "7.0.0-rc.1"], "says nothing about 7.1.0");
}

#[test]
fn out_and_back() {
    let lab = Lab::new("publish");
    let cld = lab.slug("cld");
    for version in ["7.0.0-rc.1", "7.0.0"] {
        lab.whole(version);
    }
    // only said
    let before = lab.now();
    let said = lab.ok(&publish("7.0.0-rc.1")[..7]);
    assert!(said.contains("WOULD gh release create") && said.contains("DRY_RUN") && lab.now() == before);
    // one to try: not the latest
    lab.ok(&publish("7.0.0-rc.1"));
    let at = |tag: &str, key: &str| lab.now()[&cld][tag][key].clone();
    assert_eq!((at("v7.0.0-rc.1", "draft"), at("v7.0.0-rc.1", "first"), at("v7.0.0-rc.1", "latest"), at("v6.2.0+cld.11", "latest")), (json!(false), json!(true), json!(false), json!(true)));
    assert_eq!(at("v7.0.0-rc.1", "files").as_object().unwrap().len(), 4);
    lab.ok(&["back", "--edition", "cld", "--version", "7.0.0-rc.1", "--execute"]);
    assert_eq!((at("v7.0.0-rc.1", "draft"), at("v6.2.0+cld.11", "latest")), (json!(true), json!(true)));
    // the line goes down at every step: nobody sees half of it, and the same words go on
    let start = lab.now();
    for step in 1..=6 {
        lab.state(&start);
        fs::write(lab.root.join("gh/stop.txt"), (lab.calls().lines().count() + step).to_string()).unwrap();
        lab.no(&publish("7.0.0"), "the line is down");
        let now = lab.now();
        let half = &now[&cld]["v7.0.0"];
        assert!(half.is_null() || half["draft"] == json!(true) || half["files"].as_object().unwrap().len() == 4, "{step}: {half}");
        fs::remove_file(lab.root.join("gh/stop.txt")).unwrap();
        lab.ok(&publish("7.0.0"));
        assert_eq!((at("v7.0.0", "draft"), at("v7.0.0", "latest"), at("v6.2.0+cld.11", "latest")), (json!(false), json!(true), json!(false)), "{step}");
    }
    // once more: nothing is done
    let (calls, now) = (lab.calls().lines().count(), lab.now());
    assert!(lab.ok(&publish("7.0.0")).contains("is out already, with these very files"));
    assert!(lab.now() == now && lab.calls().lines().skip(calls).all(|l| l.starts_with("release list") || l.starts_with("release view")));
    lab.no(&publish("7.0.0-rc.1"), "not above");
    // back: only said, then done; who it goes back to is the highest before it
    let said = lab.ok(&["back", "--edition", "cld", "--version", "7.0.0"]);
    assert!(said.contains("DRY_RUN") && lab.now() == now);
    lab.ok(&["back", "--edition", "cld", "--version", "7.0.0", "--execute"]);
    assert_eq!((at("v7.0.0", "draft"), at("v6.2.0+cld.11", "latest"), at("v7.0.0", "files").as_object().unwrap().len()), (json!(true), json!(true), 4), "nothing is deleted");
    lab.ok(&["back", "--edition", "cld", "--version", "7.0.0", "--execute"]);
    lab.no(&["back", "--edition", "cdx", "--version", "7.0.0"], "nothing to take back");
    assert!(!lab.calls().contains("delete"));
    // and out again
    lab.ok(&publish("7.0.0"));
    assert_eq!(at("v7.0.0", "latest"), json!(true));
}

#[test]
fn what_does_not_go_out() {
    let lab = Lab::new("refused");
    let (cld, words) = (lab.slug("cld"), publish("7.0.0"));
    lab.no(&words, "First: dw-pack sums");
    lab.sums("7.0.0");
    lab.no(&words, "First: dw-pack notes");
    lab.whole("7.0.0-rc.1");
    let at = lab.root.join("7.0.0/cld");
    fs::copy(lab.root.join("7.0.0-rc.1/cld/NOTES.md"), at.join("NOTES.md")).unwrap();
    lab.no(&words, "is of other archives");
    lab.ok(&["notes", "--edition", "cld", "--version", "7.0.0", "--out", "7.0.0"]);
    let (name, sums) = ("dw-7.0.0-cld-linux-x64.tar.gz", fs::read(at.join("SHA256SUMS")).unwrap());
    let bytes = fs::read(at.join(name)).unwrap();
    fs::write(at.join(name), "x").unwrap();
    lab.no(&words, "was changed since");
    fs::write(at.join(name), bytes).unwrap();
    let text = String::from_utf8(sums.clone()).unwrap();
    fs::write(at.join("SHA256SUMS"), text.lines().take(2).map(|l| format!("{l}\n")).collect::<String>()).unwrap();
    lab.no(&words, "3 are wanted");
    fs::write(at.join("SHA256SUMS"), sums).unwrap();
    assert!(lab.now()[&cld].get("v7.0.0").is_none(), "nothing was begun");
    // it comes up broken: a draft it stays
    fs::write(lab.root.join("gh/spoil.txt"), name).unwrap();
    lab.no(&words, "the same bytes");
    assert_eq!(lab.now()[&cld]["v7.0.0"]["draft"], json!(true));
    fs::remove_file(lab.root.join("gh/spoil.txt")).unwrap();
    lab.ok(&words);
    // what is out is never changed
    let mut now = lab.now();
    now[&cld]["v7.0.0"]["files"][name] = json!("0");
    lab.state(&now);
    lab.no(&words, "never changed");
    assert_eq!(lab.now(), now);
    // a higher one is out
    now[&cld].as_object_mut().unwrap().remove("v7.0.0");
    now[&cld]["v7.0.1"] = json!({"draft": false, "first": false, "latest": true, "files": {}});
    lab.state(&now);
    lab.no(&words, "not above");
}
