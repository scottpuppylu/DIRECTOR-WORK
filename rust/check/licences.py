"""Every crate that is linked into dw on the three systems: is its licence one we use, and does NOTICE name it? python -I -X utf8 rust/check/licences.py
Exit 0 all fine, 1 not. MIT, Apache-2.0, BSD, PSF; where a crate offers several, one of them is enough."""
import os, pathlib, re, shutil, subprocess, sys
RUST = pathlib.Path(__file__).resolve().parent.parent; FINE = {"MIT", "Apache-2.0", "BSD-2-Clause", "BSD-3-Clause", "PSF-2.0", "Python-2.0"}
TARGETS = ("x86_64-pc-windows-msvc", "x86_64-unknown-linux-gnu", "aarch64-apple-darwin", "x86_64-apple-darwin")
sys.stdout.reconfigure(encoding="utf-8"); seen, bad = {}, 0
cargo = [os.environ.get("CARGO") or shutil.which("cargo"), "tree", "--locked", "-e", "normal", "--prefix", "none", "--format", "{p}|{l}"]
for line in subprocess.run(cargo + [x for t in TARGETS for x in ("--target", t)], cwd=RUST, capture_output=True, check=True, encoding="utf-8").stdout.split("\n"):
    if "|" not in line: continue
    name, licence = line.split("|"); ours = "(" in name and "proc-macro" not in name; name, version = name.split()[:2]  # a folder in brackets: a part of this workspace
    if not ours: seen[name] = (version.lstrip("v"), licence.replace(" (*)", ""))
notice = (RUST / "NOTICE").read_text(encoding="utf-8")
for name, (version, licence) in sorted(seen.items()):
    fine = any(all(w in FINE for w in re.findall(r"[\w.-]+", part) if w != "AND") for part in re.split(r"\bOR\b|/", licence))
    said = re.search(rf"^{re.escape(name)} {re.escape(version)}\b", notice, re.M) is not None; bad += not (fine and said)
    print("OK  " if fine and said else "FAIL", name, version, licence, "" if said else "(not in NOTICE)")
print("LICENCES:", f"PASS {len(seen)}" if seen and not bad else f"FAIL {bad}"); sys.exit(bool(bad or not seen))
