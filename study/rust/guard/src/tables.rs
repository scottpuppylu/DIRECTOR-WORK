//! The words and patterns the rules go by. Data only.


pub const WRAPPERS: &[&str] = &["call", "command", "doas", "env", "exec", "ionice", "nice", "nohup", "stdbuf", "sudo", "time", "timeout", "watch", "xargs"];
pub const KEYWORD_HEADS: &[&str] = &["!", "do", "elif", "else", "if", "then", "until", "while"];
pub const PIPE_RESET: &[&str] = &["", ";", "&&", "||", "&", r#"
"#, "$(", "`"];
pub const PIPE_ITEMS: &[&str] = &["dir", "gci", "get-childitem", "get-item", "gi", "ls", "resolve-path", "rvpa"];
pub const FIND_NAME: &[&str] = &["-iname", "-name"];
pub const FIND_PATH: &[&str] = &["-ipath", "-iwholename", "-path", "-wholename"];
pub const FIND_EXEC: &[&str] = &["-exec", "-execdir", "-ok", "-okdir"];
pub const SHELL_NAMES: &[&str] = &["bash", "sh", "zsh", "dash", "ksh"];
pub const PS_VALUE_OPTS: &[&str] = &["executionpolicy", "workingdirectory", "windowstyle", "outputformat", "inputformat", "configurationname", "configurationfile", "psconsolefile", "version", "settingsfile", "custompipename", "encodedarguments"];
pub const PS_VALUE_SHORT: &[&str] = &["config", "ea", "ep", "ex", "if", "inp", "o", "of", "v", "w", "wd"];
pub const ALIAS_MAKERS: &[&str] = &["set-alias", "sal", "new-alias", "nal"];
pub const SHELL_KEYWORDS: &[&str] = &["!", "do", "elif", "else", "eval", "if", "then", "until", "while"];
pub const CALL_WORDS: &[&str] = &["&", ".", "iex", "invoke-expression"];
pub const GIT_OPTS_WITH_VALUE: &[&str] = &["--config-env", "--exec-path", "--git-dir", "--namespace", "--work-tree", "-C", "-c"];
pub const WRITE_VERBS: &[&str] = &["ac", "add-content", "attrib", "chmod", "clc", "clear-content", "copy", "copy-item", "cp", "cpi", "dd", "del", "erase", "icacls", "install", "ln", "mi", "move", "move-item", "mv", "new-item", "ni", "out-file", "remove-item", "ren", "rename", "rename-item", "ri", "rm", "rni", "robocopy", "rsync", "sc", "scp", "set-content", "set-item", "si", "tee", "tee-object", "touch", "truncate", "unlink", "xcopy"];
pub const GIT_WRITES: &[&str] = &["checkout", "mv", "restore", "rm"];
pub const TREE_VALUE_LONG: &[&str] = &["--authority", "--charset", "--filelimit", "--gitfile", "--hintro", "--houtro", "--infofile", "--scheme", "--sort", "--timefmt"];
pub const COPY_VERBS: &[&str] = &["copy", "copy-item", "cp", "cpi", "install", "ln", "robocopy", "rsync", "scp", "xcopy"];
pub const PS_VALUE_PARAMS: &[&str] = &["-attributes", "-credential", "-delimiter", "-encoding", "-exclude", "-filter", "-include", "-inputobject", "-itemtype", "-mode", "-stream", "-target", "-type", "-value", "-width"];
pub const PS_PATH_PARAMS: &[&str] = &["-filepath", "-literalpath", "-lp", "-newname", "-path", "-pspath"];
pub const FIRST_PATH_ONLY: &[&str] = &["ac", "add-content", "new-item", "ni", "out-file", "sc", "set-content"];
pub const PS_COMMON: &[&str] = &["erroraction", "warningaction", "informationaction", "progressaction", "errorvariable", "warningvariable", "informationvariable", "outvariable", "outbuffer", "pipelinevariable"];
pub const PS_COMMON_SHORT: &[&str] = &["ea", "ev", "infa", "iv", "ob", "ov", "proga", "pv", "wa", "wv"];
pub const RUNNERS: &[&str] = &["conda", "hatch", "mamba", "micromamba", "pdm", "pipenv", "pixi", "poetry", "rye", "uv"];
pub const RUNNER_VALUE_OPTS: &[&str] = &["--cwd", "--directory", "--env-file", "--environment", "--extra", "--group", "--index", "--index-url", "--name", "--package", "--prefix", "--project", "--python", "--with", "--with-editable", "--with-requirements", "-e", "-n", "-p"];
pub const JS_CODE: &[&str] = &["--eval", "--print", "-e", "-ep", "-p", "-pe"];
pub const JS_VALUE: &[&str] = &["--conditions", "--env-file", "--experimental-loader", "--import", "--input-type", "--inspect-port", "--loader", "--require", "--stack-size", "--title", "-C", "-r"];
pub const PATH_STEPS: &[&str] = &["Path", "PosixPath", "PurePath", "PurePosixPath", "PureWindowsPath", "WindowsPath", "absolute", "cwd", "expanduser", "home", "joinpath", "parent", "resolve", "with_name", "with_stem", "with_suffix"];
pub const OTHER_BINDINGS: &[&str] = &[r#"\bfor\s*(?:\(\s*)?(?:(?:const|let|var|my|our)\s+)?([^;\n]*?)\s+(?:in|of)\b"#, r#"\bforeach\s*(?:\(\s*)?(?:my\s+)?([^;\n{]*)"#, r#"\bas\s+([^:;\n)]*)"#, r#"\b(?:def|function|sub)\b[^(\n]*\(([^)]*)\)"#, r#"\blambda\b([^:\n]*):"#, r#"\(([^()]*)\)\s*=>"#, r#"([A-Za-z_$][\w$]*)\s*=>"#, r#"\|([^|\n]*)\|"#, r#"\bimport\b([^;\n]*)"#, r#"\bcatch\s*\(([^)]*)\)"#, r#"\b(?:my|our|local|list)\s*\(([^)]*)\)"#, r#"(?:^|[;\n{])\s*(?:(?:const|let|var)\s*)?(?:[\[{(]\s*)?([$@]?[A-Za-z_$][\w$]*(?:\s*,\s*[*$@]?[A-Za-z_$][\w$]*)+)\s*(?:[\]})]\s*)?=(?![=~>])"#, r#"(?:const|let|var)\s*[\[{]([^=]*?)[\]}]\s*="#, r#"([$@]?[A-Za-z_$][\w$]*)\s*(?:\*\*|//|<<|>>|\|\||&&|\?\?|[-+*/%|&^.@])=(?!=)"#, r#"([$@]?[A-Za-z_$][\w$]*)\s*(?::=|\+\+|--)"#, r#"(?:\+\+|--)\s*([$@]?[A-Za-z_$][\w$]*)"#];
pub const WRITE_TOOLS: &[&str] = &["Write", "Edit", "MultiEdit", "NotebookEdit"];
pub const SHELL_TOOLS: &[&str] = &["Bash", "PowerShell", "Monitor"];
pub const PATH_FIELDS: &[&str] = &["file_path", "notebook_path", "path"];
pub const PATTERN_FIRST: &[&str] = &["awk", "egrep", "fgrep", "findstr", "gawk", "grep", "gsed", "rg", "sed", "select-string", "sls"];
pub const CD_WORDS: &[&str] = &["cd", "chdir", "pop-location", "popd", "push-location", "pushd", "set-location", "sl"];
pub const PUSH_FLAGS: &[&str] = &["--no-follow-tags", "--no-progress", "--porcelain", "--progress", "--quiet", "--set-upstream", "--verbose", "--verify", "-q", "-u", "-v"];
pub const KEPT_BRANCHES: &[&str] = &["main", "master", "trunk"];
pub const BRANCH_DELETE: &[&str] = &["--delete", "-D", "-d"];
pub const TEXT_COMMANDS: &[&str] = &["add-content", "cat", "cd", "cut", "date", "diff", "done", "echo", "egrep", "false", "fgrep", "fi", "for", "gc", "get-childitem", "get-content", "get-date", "grep", "head", "ls", "mkdir", "nl", "out-file", "out-null", "out-string", "printf", "pwd", "rg", "select-string", "set-content", "sleep", "sls", "tail", "tee", "tr", "true", "uniq", "wc", "write-host", "write-output"];
pub const GIT_TEXT: &[&str] = &["add", "blame", "commit", "diff", "grep", "log", "ls-files", "rev-parse", "show", "status"];
pub const TEXT_FILES: &[&str] = &[".md", ".txt", ".log", ".rst", ".csv"];
pub const PY_MODULES: &[&str] = &["collections", "csv", "datetime", "hashlib", "io", "itertools", "json", "math", "os", "pathlib", "re", "subprocess", "sys", "textwrap", "time"];
pub const PY_NAMES: &[&str] = &["Path", "all", "any", "dict", "enumerate", "float", "int", "isinstance", "len", "list", "max", "min", "open", "print", "range", "repr", "set", "sorted", "str", "sum", "tuple", "zip"];
pub const PY_ATTRS: &[&str] = &["DEVNULL", "PIPE", "Path", "STDOUT", "StringIO", "abspath", "append", "argv", "basename", "close", "count", "datetime", "decode", "dirname", "dump", "dumps", "encode", "end", "endswith", "exists", "extend", "find", "findall", "finditer", "format", "get", "getcwd", "glob", "group", "index", "insert", "is_dir", "is_file", "isoformat", "items", "iterdir", "join", "keys", "load", "loads", "lower", "lstrip", "match", "mkdir", "name", "now", "open", "parent", "parents", "path", "read", "read_bytes", "read_text", "readline", "readlines", "relative_to", "replace", "resolve", "returncode", "rglob", "rsplit", "rstrip", "search", "split", "splitlines", "start", "startswith", "stderr", "stdin", "stdout", "stem", "strftime", "strip", "sub", "suffix", "today", "upper", "values", "write", "write_bytes", "write_text", "writelines"];
pub const PY_CALL_OPTIONS: &[&str] = &["capture_output", "check", "cwd", "encoding", "errors", "stderr", "stdout", "text", "timeout"];
pub const READ_ONLY: &[&str] = &["basename", "cat", "cd", "cmp", "cut", "date", "diff", "dirname", "echo", "egrep", "false", "fgrep", "grep", "head", "ls", "md5sum", "nl", "pwd", "sha256sum", "sleep", "stat", "tail", "tr", "true", "wc"];
pub const READ_GIT: &[&str] = &["blame", "cat-file", "describe", "diff", "log", "ls-files", "ls-tree", "merge-base", "rev-list", "rev-parse", "show", "status"];
pub const READ_JOIN: &[&str] = &["!", "do", "elif", "else", "if", "then", "time", "until", "while"];
pub const READ_ALONE: &[&str] = &["done", "fi", "{", "}"];
pub const NULL_SINKS: &[&str] = &["$null", "/dev/null", "nul", "nul:"];
pub const GIT_CHANGES: &[&str] = &["add", "am", "apply", "bisect", "branch", "bundle", "checkout", "checkout-index", "cherry-pick", "clean", "clone", "commit", "commit-tree", "config", "fast-import", "fetch", "filter-branch", "filter-repo", "format-patch", "gc", "hash-object", "init", "lfs", "maintenance", "merge", "merge-file", "mergetool", "mv", "notes", "pack-refs", "prune", "pull", "push", "read-tree", "rebase", "reflog", "remote", "repack", "replace", "reset", "restore", "revert", "rm", "sparse-checkout", "stash", "submodule", "switch", "symbolic-ref", "tag", "unpack-objects", "update-index", "update-ref", "update-server-info", "worktree"];
pub const LIST_FLAGS: &[&str] = &["--abbrev", "--all", "--color", "--column", "--contains", "--format", "--ignore-case", "--list", "--merged", "--no-abbrev", "--no-color", "--no-column", "--no-contains", "--no-merged", "--omit-empty", "--points-at", "--remotes", "--show-current", "--sort", "--verbose", "-a", "-i", "-l", "-r", "-v", "-vv"];
pub const LIST_VALUE: &[&str] = &["--contains", "--format", "--merged", "--no-contains", "--no-merged", "--points-at", "--sort"];
pub const CONFIG_READ: &[&str] = &["--get", "--get-all", "--get-color", "--get-colorbool", "--get-regexp", "--get-urlmatch", "--list", "-l"];
pub const CONFIG_WRITE: &[&str] = &["--add", "--edit", "--remove-section", "--rename-section", "--replace-all", "--unset", "--unset-all", "-e"];
pub const GIT_TEXT_OPTS: &[&str] = &["--author", "--committer", "--file", "--format", "--grep", "--invert-grep-pattern", "--message", "--pretty", "--push-option", "--reflog-message", "--template", "--trailer", "-F", "-m", "-o", "-t"];
pub const MAKE_DIRS: &[&str] = &["md", "mkdir"];
pub const PATCH_VALUE: &[&str] = &["--directory", "--input", "--output", "--reject-file", "-B", "-D", "-F", "-V", "-Y", "-d", "-g", "-i", "-o", "-p", "-r", "-z"];
pub const NOT_LOOKED: &[&str] = &[".dw_trash", ".git", ".venv", "Library", "__pycache__", "node_modules", "venv"];
pub const LOOKS: &[&str] = &[":", "dir", "echo", "gci", "get-childitem", "get-location", "ls", "md", "mkdir", "pwd", "test-path", "true", "write-host", "write-output"];
pub const RUN_OUTPUT: &[&str] = &[".log", ".tmp", ".out", ".diff", ".patch", ".bak", ".pyc"];
pub const CHECKOUT_VALUES: &[&str] = &["--conflict", "--orphan", "--pathspec-from-file", "--source"];
pub const RSYNC_VALUES: &[&str] = &["--backup-dir", "--block-size", "--bwlimit", "--checksum-choice", "--chmod", "--chown", "--compare-dest", "--compress-choice", "--contimeout", "--copy-dest", "--exclude", "--exclude-from", "--files-from", "--filter", "--groupmap", "--include", "--include-from", "--link-dest", "--log-file", "--max-delete", "--max-size", "--min-size", "--modify-window", "--out-format", "--partial-dir", "--password-file", "--port", "--protocol", "--remote-option", "--rsh", "--rsync-path", "--skip-compress", "--sockopts", "--suffix", "--temp-dir", "--timeout", "--usermap"];
pub const RELEASE_WORDS: &[&str] = &["--discussion-category", "--notes", "--notes-start-tag", "--repo", "--target", "--title", "-R", "-n", "-t"];
pub const RELEASE_ALONE: &[&str] = &["--draft", "--fail-on-no-commits", "--generate-notes", "--latest", "--notes-from-tag", "--prerelease", "--verify-tag", "-d", "-p"];
pub const PY_STARTS: &[&str] = &["os.popen", "os.system", "subprocess.Popen", "subprocess.call", "subprocess.check_call", "subprocess.check_output", "subprocess.getoutput", "subprocess.getstatusoutput", "subprocess.run"];
pub const PY_SAME_PATH: &[&str] = &["Path", "PurePath", "glob.glob", "glob.iglob", "list", "os.fspath", "os.path.abspath", "os.path.expanduser", "os.path.normpath", "os.path.realpath", "pathlib.Path", "reversed", "set", "sorted", "str"];
pub const PY_COPIES: &[&str] = &["copy", "copy2", "copyfile", "copytree", "move"];
pub const LOOSER: &[&str] = &["acceptEdits", "auto", "bypassPermissions", "dontAsk"];
pub const MCP_READING: &[&str] = &["check", "count", "describe", "fetch", "find", "get", "guide", "help", "list", "lookup", "query", "read", "search", "show", "status", "view", "wait"];
pub const MCP_ASKED: &[&str] = &["delete", "send", "pay", "config"];
pub const RUN_KINDS: &[&str] = &["send", "delete", "tag", "data", "leak", "skip"];
pub const NAMES_NEXT: &[&str] = &["add", "check", "count", "describe", "exec", "fetch", "find", "get", "guide", "help", "install", "list", "lookup", "query", "read", "remove", "run", "search", "show", "status", "test", "uninstall", "update", "upgrade", "view", "wait"];

pub fn wrapper_value_opts(name: &str) -> &'static [&'static str] {
    match name {
        "sudo" => &["--chdir", "--close-from", "--command-timeout", "--group", "--host", "--other-user", "--prompt", "--role", "--type", "--user", "-C", "-D", "-T", "-U", "-g", "-h", "-p", "-r", "-t", "-u"],
        "env" => &["--chdir", "--unset", "-C", "-u"],
        "time" => &["--format", "--output", "-f", "-o"],
        "exec" => &["-a"],
        "xargs" => &["--arg-file", "--delimiter", "--eof", "--max-args", "--max-chars", "--max-lines", "--max-procs", "--process-slot-var", "-E", "-I", "-L", "-P", "-a", "-d", "-n", "-s"],
        "nice" => &["--adjustment", "-n"],
        "timeout" => &["--kill-after", "--signal", "-k", "-s"],
        "ionice" => &["-c", "-n", "-p"],
        "stdbuf" => &["-e", "-i", "-o"],
        "doas" => &["-C", "-u"],
        "watch" => &["--interval", "-n"],
        _ => &[],
    }
}

pub fn opts_with_value(name: &str) -> &'static [&'static str] {
    match name {
        "ssh" => &["-F", "-J", "-P", "-S", "-c", "-i", "-l", "-o", "-p"],
        "scp" => &["-F", "-J", "-P", "-S", "-c", "-i", "-l", "-o", "-p"],
        "sftp" => &["-F", "-J", "-P", "-S", "-c", "-i", "-l", "-o", "-p"],
        "rsync" => &["--exclude", "--exclude-from", "--rsh", "-e"],
        "tar" => &["--exclude"],
        "git" => &["--config-env", "--exec-path", "--git-dir", "--namespace", "--work-tree", "-C", "-c"],
        "gh" => &["--repo", "-R"],
        "aws" => &["--ca-bundle", "--cli-binary-format", "--cli-connect-timeout", "--cli-read-timeout", "--color", "--endpoint-url", "--output", "--profile", "--query", "--region"],
        "az" => &["--name", "--output", "--query", "--resource-group", "--subscription", "-g", "-n", "-o"],
        "gcloud" => &["--account", "--configuration", "--filter", "--format", "--location", "--project", "--region", "--verbosity", "--zone"],
        "docker" => &["--ansi", "--config", "--context", "--env-file", "--file", "--host", "--log-level", "--profile", "--progress", "--project-directory", "--project-name", "-H", "-c", "-f", "-l", "-p"],
        "docker-compose" => &["--ansi", "--env-file", "--file", "--profile", "--progress", "--project-directory", "--project-name", "-f", "-p"],
        "kubectl" => &["--as", "--cluster", "--context", "--field-selector", "--filename", "--grace-period", "--kubeconfig", "--namespace", "--output", "--selector", "--server", "--timeout", "--user", "-f", "-l", "-n", "-o", "-s"],
        "helm" => &["--kube-context", "--kubeconfig", "--namespace", "--timeout", "-n"],
        "grep" => &["--context", "--max-count", "-A", "-B", "-C", "-D", "-d", "-m"],
        "rg" => &["--glob", "--max-count", "--type", "--type-not", "-A", "-B", "-C", "-M", "-T", "-g", "-j", "-m", "-t"],
        "oc" => &["--as", "--cluster", "--context", "--field-selector", "--filename", "--grace-period", "--kubeconfig", "--namespace", "--output", "--selector", "--server", "--timeout", "--user", "-f", "-l", "-n", "-o", "-s"],
        "podman" => &["--ansi", "--config", "--context", "--env-file", "--file", "--host", "--log-level", "--profile", "--progress", "--project-directory", "--project-name", "-H", "-c", "-f", "-l", "-p"],
        "podman-compose" => &["--ansi", "--env-file", "--file", "--profile", "--progress", "--project-directory", "--project-name", "-f", "-p"],
        _ => &[],
    }
}

pub fn git_long(name: &str) -> &'static [&'static str] {
    match name {
        "branch" => &["--abbrev", "--all", "--color", "--column", "--contains", "--copy", "--create-reflog", "--delete", "--edit-description", "--force", "--format", "--ignore-case", "--list", "--merged", "--move", "--no-abbrev", "--no-color", "--no-column", "--no-contains", "--no-merged", "--no-track", "--omit-empty", "--points-at", "--quiet", "--recurse-submodules", "--remotes", "--set-upstream-to", "--show-current", "--sort", "--track", "--unset-upstream", "--verbose"],
        "tag" => &["--abbrev", "--all", "--annotate", "--cleanup", "--color", "--column", "--contains", "--create-reflog", "--delete", "--edit", "--file", "--force", "--format", "--ignore-case", "--list", "--local-user", "--merged", "--message", "--no-abbrev", "--no-color", "--no-column", "--no-contains", "--no-create-reflog", "--no-edit", "--no-merged", "--no-sign", "--omit-empty", "--points-at", "--remotes", "--show-current", "--sign", "--sort", "--trailer", "--verbose", "--verify", "-n"],
        "config" => &["--add", "--blob", "--bool", "--bool-or-int", "--default", "--edit", "--expiry-date", "--file", "--fixed-value", "--get", "--get-all", "--get-color", "--get-colorbool", "--get-regexp", "--get-urlmatch", "--global", "--includes", "--int", "--list", "--local", "--name-only", "--no-includes", "--no-type", "--null", "--path", "--remove-section", "--rename-section", "--replace-all", "--show-origin", "--show-scope", "--system", "--type", "--unset", "--unset-all", "--worktree"],
        _ => &[],
    }
}

pub fn long_value_opts(name: &str) -> &'static [&'static str] {
    match name {
        "py" => &["--check-hash-based-pycs"],
        "ruby" => &["--encoding", "--external-encoding", "--internal-encoding"],
        _ => &[],
    }
}

pub const PS_LIST: &str = r#"(?<![\w$\])])@\(\s*((?:'[^'\n]*'|\"[^\"$`\n]*\")(?:\s*,\s*(?:'[^'\n]*'|\"[^\"$`\n]*\"))*)\s*\)(?=\s*(?:[;|\n)}]|-\w|$))"#;
pub const FETCHES: &str = r#"(?i)(?<![\w-])(?:curl|wget|iwr|irm|invoke-webrequest|invoke-restmethod)(?![\w-])"#;
pub const FETCHED_CODE: &str = r#"(?:\s(?:-[a-z]*c|-e|-E|-r|-p|-pe|--eval|--print)\s+|(?<![1-9])<<<\s*)["']?(?:\$\(|`)([^;|&)`]*)"#;
pub const DYNAMIC_HEAD: &str = r#"^"?(?:\$\((?!\()|`|\$'|\$\{?[0-9@*])"#;
pub const PS_VAR: &str = r#"\$(?:env:)?\{?([A-Za-z_]\w*)\}?"#;
pub const BASH_ASSIGN: &str = r#"\s*(?:(?:export|readonly|local)\s+|declare\s+(?:-\w+\s+)*)?([A-Za-z_]\w*)=('[^']*'|\"[^\"`]*\"|[^\s'\"$`;&|()]*)\s*"#;
pub const PS_ASSIGN: &str = r#"\s*\$(?:env:)?([A-Za-z_]\w*)\s*=\s*('[^']*'|\"[^\"$`]*\")\s*"#;
pub const BASH_INNER_VAR: &str = r#"\$(?:\{([A-Za-z_]\w*)\}|([A-Za-z_]\w*))"#;
pub const SAFE_WORD: &str = r#"[\w@%+=:,./~\\-]+"#;
pub const BASH_VAR_HEAD: &str = r#"(\s*(?:[A-Za-z_]\w*=\S*\s+)*)(\"?\$\{?([A-Za-z_]\w*)\}?\"?)(?=\s|$)"#;
pub const NAMES_HEAD: &str = r#"\s*(?:[A-Za-z_]\w*=\S*\s+)*(\"?(?:\$(?:\{[A-Za-z_]\w*\}|[A-Za-z_]\w*)){2,}\"?)(?=\s|$)"#;
pub const PS_VAR_HEAD: &str = r#"(\s*[&.]\s*)(\"?\$(?:env:)?\{?([A-Za-z_]\w*)\}?\"?)(?=\s|$)"#;
pub const SHELL_WORD: &str = r#"(?<![\w.-])(?:ba|z|da|k)?sh(?:\.exe)?(?![\w.-])"#;
pub const READ_WORD: &str = r#"(?:/[\w.+-]+)+|-{0,2}[A-Za-z][\w-]*"#;
pub const DEFAULT_HEAD: &str = r#"\$\{([A-Za-z_]\w*):?[-=]([^{}$`]+)\}"#;
pub const FD_DUP: &str = r#"[\d*]?>&(\d+|-)"#;
pub const HEREDOC: &str = r#"<<(-?)[ \t]*(?:'([^'\n]*)'|"([^"\n]*)"|\\([^\s;&|<>()'"]+)|([^\s;&|<>()'"]+))"#;
pub const DOTNET_WRITE: &str = "::(write|append|copy|move|delete|replace|create)";
pub const LINE_WORD: &str = r#"'([^']*)'|"([^"]*)"|([^\s'"(),;|&<>]+)"#;
pub const CODE_HOME: &str = r#"(?:pathlib\.)?Path\.home\(\)|os\.homedir\(\)|Dir\.home|(?:os\.environ|process\.env|ENV|\$ENV|\$_SERVER|\$_ENV)(?:\[\s*['\"](?:HOME|USERPROFILE)['\"]\s*\]|\{\s*['\"]?(?:HOME|USERPROFILE)['\"]?\s*\}|\.(?:HOME|USERPROFILE))|(?:os\.environ\.get|os\.getenv|getenv|ENV\.fetch|Deno\.env\.get)\(\s*['\"](?:HOME|USERPROFILE)['\"]\s*\)|os\.path\.expanduser\(\s*['\"]~['\"]\s*\)"#;
pub const JOIN_CALLS: &str = r#"(?:pathlib\.)?(?:Pure(?:Posix|Windows)?)?Path|os\.path\.join|path\.(?:posix\.|win32\.)?(?:join|resolve)|File\.join|Pathname\.new|Pathname"#;
pub const SAME_CALLS: &str = r#"str|String|os\.fspath|os\.path\.(?:abspath|realpath|normpath|expanduser)|path\.(?:normalize|posix\.normalize)|File\.(?:expand_path|absolute_path)|realpath|fs\.realpathSync"#;
pub const SAME_SUFFIX: &str = r#"\.(?:resolve|absolute|expanduser|as_posix|toString|to_s|to_path|cleanpath|expand_path)(?:\(\s*\))?$"#;
pub const MODULE_RECEIVER: &str = r#"(?:[\w$]+\.)*(?:os|shutil|fs|fsp|fse|promises|io|pathlib|codecs|gzip|bz2|lzma|tarfile|zipfile|File|FileUtils|Dir|IO|Deno|Bun)"#;
pub const PATH_RECEIVER: &str = r#"\(*\s*(?:pathlib\.)?(?:Pure(?:Posix|Windows)?)?Path\b"#;
pub const WRITE_FLAGS: &str = r#"(?:O_|::)?(?:WRONLY|RDWR|CREAT|APPEND|TRUNC)\b|\b(?:write|append|create|truncate|createNew)\s*:\s*true"#;
pub const MODE_LITERAL: &str = r#"(['"])[rbtU]{0,2}(?:[wax][bt+]{0,2}|\+[bt]?)\1"#;
pub const STATEMENT_END: &str = r#"[;\n}]|\s(?:or|and|if|unless|do|rescue|while|until)\b|\s(?:\|\||&&|\{)"#;
pub const REDIRECT_OP: &str = r#"[0-9&*]*(<<<|<<-?|<|>>|>\||>)(.*)"#;
pub const RUNS_PY: &str = r#"(?<![\w.])(?:subprocess\s*\.\s*\w+|os\s*\.\s*(?:system|popen|exec\w*|spawn\w*|posix_spawn\w*)|(?:check_call|check_output|Popen|getoutput|getstatusoutput))\s*\("#;
pub const RUNS_JS: &str = r#"(?<![\w$])(?:child_process|execSync|execFileSync|spawnSync|execa|\$`|Bun\s*\.\s*(?:spawn\w*|\$))|(?<![\w$.])(?:exec|execFile|spawn|fork)\s*\("#;
pub const RUNS_DENO: &str = r#"Deno\s*\.\s*(?:Command|run)\b"#;
pub const RUNS_PERL: &str = r#"(?<![\w$])(?:system|exec|qx)\b|`"#;
pub const RUNS_RUBY: &str = r#"(?<![\w$.])(?:system|exec|spawn|%x)\b|`|(?<![\w])(?:Open3|IO\s*\.\s*popen|Process\s*\.\s*spawn)"#;
pub const RUNS_PHP: &str = r#"(?<![\w$])(?:shell_exec|exec|system|passthru|proc_open|popen|pcntl_exec)\s*\(|`"#;

pub enum What {
    Open,
    PerlOpen,
    Itself,
    PathSelfAnd0,
    PathOpen,
    Copy,
    All,
    At(&'static [usize]),
}

/// Which calls of a program's text write: the languages, the call, what it writes, what the text has to hold as well.
pub const CODE_WRITES: &[(&[&str], &str, What, &str)] = &[
    (&["py", "js", "ruby", "php", "deno"], r#"(?<![\w$.])(?:(?:fs\.)?promises\.|(?:io|codecs|builtins|os|gzip|bz2|lzma|tarfile|fs|fsp|File|Kernel|IO|Deno)\.)?(?:openSync|open|fopen)|(?<![\w$.])File\.new"#, What::Open, ""),
    (&["perl"], r#"(?<![\w$&>:])open"#, What::PerlOpen, ""),
    (&["py"], r#"\.(?:write_text|write_bytes|unlink|touch|rmdir|symlink_to|hardlink_to)"#, What::Itself, ""),
    (&["py"], r#"\.(?:rename|replace)"#, What::PathSelfAnd0, ""),
    (&["py"], r#"\.open"#, What::PathOpen, ""),
    (&["py"], r#"(?<![\w$.])shutil\.(?:copyfile|copytree|copy2|copy)"#, What::Copy, ""),
    (&["py"], r#"(?<![\w$.])(?:copyfile|copytree|copy2|copy)"#, What::Copy, r#"\bfrom\s+shutil\s+import\b"#),
    (&["py"], r#"(?<![\w$.])shutil\.move"#, What::At(&[0, 1]), ""),
    (&["py"], r#"(?<![\w$.])move"#, What::At(&[0, 1]), r#"\bfrom\s+shutil\s+import\b"#),
    (&["py"], r#"(?<![\w$.])shutil\.rmtree"#, What::At(&[0]), ""),
    (&["py"], r#"(?<![\w$.])rmtree"#, What::At(&[0]), r#"\bfrom\s+shutil\s+import\b"#),
    (&["py"], r#"(?<![\w$.])os\.(?:removedirs|remove|unlink|rmdir|truncate)"#, What::At(&[0]), ""),
    (&["py"], r#"(?<![\w$.])(?:removedirs|remove|unlink|rmdir|truncate)"#, What::At(&[0]), r#"\bfrom\s+os\s+import\b"#),
    (&["py"], r#"(?<![\w$.])os\.(?:renames|rename|replace)"#, What::At(&[0, 1]), ""),
    (&["py"], r#"(?<![\w$.])(?:renames|rename|replace)"#, What::At(&[0, 1]), r#"\bfrom\s+os\s+import\b"#),
    (&["py"], r#"(?<![\w$.])os\.(?:symlink|link)"#, What::At(&[1]), ""),
    (&["js"], r#"(?<![\w$])(?:(?:writeFile|appendFile|outputFile|outputJson|writeJson)(?:Sync)?|createWriteStream|(?:truncate|unlink|rmdir|rm|remove|emptyDir)Sync)"#, What::At(&[0]), ""),
    (&["js"], r#"(?<![\w$])(?:fs|fsp|fse|promises)\.(?:unlink|rmdir|rm|truncate|remove|emptyDir)"#, What::At(&[0]), ""),
    (&["js"], r#"(?<![\w$])(?:copyFile|cp|copy)Sync|(?<![\w$])copyFile|(?<![\w$])(?:fs|fsp|fse|promises)\.(?:cp|copy)"#, What::Copy, ""),
    (&["js"], r#"(?<![\w$])(?:rename|move)Sync|(?<![\w$])(?:fs|fsp|fse|promises)\.(?:rename|move)"#, What::At(&[0, 1]), ""),
    (&["js"], r#"(?<![\w$])Bun\.write"#, What::At(&[0]), ""),
    (&["deno"], r#"(?<![\w$])Deno\.(?:writeTextFile|writeFile|remove|truncate|create)(?:Sync)?"#, What::At(&[0]), ""),
    (&["deno"], r#"(?<![\w$])Deno\.rename(?:Sync)?"#, What::At(&[0, 1]), ""),
    (&["deno"], r#"(?<![\w$])Deno\.copyFile(?:Sync)?"#, What::Copy, ""),
    (&["ruby"], r#"(?<![\w$])(?:File|IO)\.(?:binwrite|write)"#, What::At(&[0]), ""),
    (&["ruby"], r#"(?<![\w$])File\.(?:delete|unlink)"#, What::All, ""),
    (&["ruby"], r#"(?<![\w$])File\.rename"#, What::At(&[0, 1]), ""),
    (&["ruby"], r#"(?<![\w$])FileUtils\.(?:rm_rf|rm_r|rm_f|rm|remove_file|remove_dir|remove|touch|rmdir)"#, What::At(&[0]), ""),
    (&["ruby"], r#"(?<![\w$])FileUtils\.(?:mv|move)"#, What::At(&[0, 1]), ""),
    (&["ruby"], r#"(?<![\w$])FileUtils\.(?:cp_r|cp|copy_file|copy|install|ln_sf|ln_s|ln)"#, What::Copy, ""),
    (&["perl"], r#"(?<![\w$&>:])unlink"#, What::All, ""),
    (&["perl"], r#"(?<![\w$&>:])rename"#, What::At(&[0, 1]), ""),
    (&["perl"], r#"(?<![\w$&>:])(?:File::Copy::)?(?:copy|cp)"#, What::Copy, "File::Copy"),
    (&["perl"], r#"(?<![\w$&>:])(?:File::Copy::)?(?:move|mv)"#, What::At(&[0, 1]), "File::Copy"),
    (&["php"], r#"(?<![\w$>:])(?:file_put_contents|unlink|touch|rmdir)"#, What::At(&[0]), ""),
    (&["php"], r#"(?<![\w$>:])rename"#, What::At(&[0, 1]), ""),
    (&["php"], r#"(?<![\w$>:])copy"#, What::Copy, ""),
];
