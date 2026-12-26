import os, pathlib, platform, shutil, subprocess, sys, tempfile, time
G = "test_b20_req_a_check_sees_its_change,test_evidence_match,test_final_skip_old_300,test_ki_299_plain_push_leaves_the_deny_list,test_ki_220_substitutions_and_unknown_reads,test_ki_062_user_gitconfig_sealed,test_b20_guard_samples_replay,test_ki_313_spec_gate_switched_off,test_acceptance,test_ki_299_approved_push_runs_in_block_mode,test_ki_331_partial_runs_say_what_they_leave_out,test_b20_516_a_call_answered_in_the_process_is_compared,test_b2a_hook_runs_from_a_folder_the_shell_would_change,test_ki_211_brief_history_spec_gate_only,test_ki_305_guard_wrapper,test_candidate,test_escape_warnings_400b8g,test_b20_498_an_old_test_that_fails_by_chance,test_base_ref_222,test_b3b_cut_off_upgrade,test_ki_264_selftest_only,test_scope,test_review,test_b20_guard_a_yes_lets_it_go,test_c3w_hook2_release_rules_manual,test_ki_418_a_yes_from_another_conversation,test_ki_215_pid_scan_covers_adapters,test_b20_doctor_reads_the_platform"
win = os.name == "nt"
print("CPU", platform.processor(), os.cpu_count(), "TEMP", tempfile.gettempdir(), "RUNNER_TEMP", os.environ.get("RUNNER_TEMP"))
if win:
    print(subprocess.run(["powershell", "-NoProfile", "-Command", "Get-CimInstance Win32_Processor | % Name; Get-Volume | ft DriveLetter,FileSystem,Size,SizeRemaining; Get-MpComputerStatus | fl RealTimeProtectionEnabled,AntivirusEnabled,BehaviorMonitorEnabled"], capture_output=True, text=True).stdout)
else:
    print(subprocess.run("lscpu | grep 'Model name'; df -h / /dev/shm /mnt; free -g", shell=True, capture_output=True, text=True).stdout)
other = pathlib.Path(os.environ["RUNNER_TEMP"], "t") if win else pathlib.Path("/dev/shm/t")
other.mkdir()
ways = {"usual4": (None, 4), "temp4": (other, 4), "usual6": (None, 6), "temp6": (other, 6)}
for name in [*ways, *reversed(ways)]:
    where, jobs = ways[name]
    env = dict(os.environ, **({"TEMP": str(where), "TMP": str(where), "TMPDIR": str(where)} if where else {}))
    t = time.monotonic()
    done = subprocess.run([sys.executable, "-I", "-X", "utf8", "tools/selftest.py", "--jobs", str(jobs), "--only", G], env=env, capture_output=True, encoding="utf-8", errors="replace")
    print("WAY", name, f"{time.monotonic() - t:.0f}s", done.stdout.strip().splitlines()[-1][:200], flush=True)
    if done.returncode:
        print("\n".join(l[:400] for l in done.stdout.splitlines() if "FAIL" in l or l.startswith("  -"))[:3000], flush=True)
