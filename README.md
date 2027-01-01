# Trial: the same rules, the same answers, on Linux, macOS and Windows

`.github/workflows/e24.yml` runs this on ubuntu-24.04, macos-latest and windows-latest:

1. `cargo build --release --locked` (Rust 1.101.0);
2. `check/make.py` makes the questions, the Rust program and Python 3.11.9 answer them, `check/run.py` compares them word for word;
3. rules that explode are stopped by the step limit;
4. 8 programs append to one file at the same time; lost and joined lines are counted;
5. start-up time (30 runs, median) and the size of the program.

The result is in the job summary. Any difference fails the job; it is printed with both answers.

By hand: `cargo build --release --locked`, then `python -I -X utf8 -B check/run.py out`.

`data/rules.jsonl` holds only rules written in the project's own public files. All texts are made by `check/make.py`.
