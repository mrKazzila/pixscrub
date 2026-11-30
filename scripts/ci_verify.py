"""Run native release checks and retain evidence of platform-specific tests."""

import argparse
import json
import os
import platform
import re
import subprocess
import sys
from pathlib import Path

from release import ROOT, TARGETS


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, required=True)
    target = parser.parse_args().target
    os.chdir(ROOT)
    evidence = ROOT / "verification"
    evidence.mkdir(exist_ok=True)
    host = platform.platform()
    if sys.platform == "win32":
        host = subprocess.check_output(
            ["powershell", "-NoProfile", "-Command",
             "(Get-CimInstance Win32_OperatingSystem).Caption"],
            text=True,
        ).strip() + f" ({host})"
    elif sys.platform.startswith("linux"):
        host = platform.freedesktop_os_release()["PRETTY_NAME"] + f" ({host})"
    required = [
        "missing_exiftool_stops_all_commands_but_allows_help",
        "real_tool_replacement_failure_and_hardlink_safety",
        "documented_metadata_lists_and_text_are_written_by_real_exiftool",
    ]
    if sys.platform.startswith("linux"):
        required += [
            "non_utf8_paths_preserve_entire_batch",
            "non_utf8_output_is_rejected_before_processing",
            "directory_symlinks_cannot_escape_or_alias_destinations_even_when_missing",
            "scan_formats_symlinks_and_workers",
            "recursive_scan_extensions_links_sorting_and_default_report",
            "top_level_link_is_resolved_like_typer",
        ]
    if sys.platform == "win32":
        required += [
            "locked_windows_destination_survives_failed_replacement",
            "windows_multiline_values_are_rejected_with_the_key_before_writing",
            "process::windows_tests::deadline_covers_blocked_stdin_and_reaps_child_pid",
        ]
    result = {
        "target": target,
        "host": host,
        "architecture": platform.machine(),
        "commit": os.environ.get("GITHUB_SHA"),
        "run": os.environ.get("GITHUB_RUN_ID"),
        "required_tests": required,
        "confirmed_tests": [],
        "tests": "not run",
        "release": "not run",
        "archive_smoke": "not run",
        "windows_console_ctrl_c": "not tested; timeout is a separate check",
    }

    def run(stage: str, args: list[str]) -> str:
        result[stage] = "failed"
        with (evidence / f"{stage}.log").open("w", encoding="utf-8") as log:
            with subprocess.Popen(
                args, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                text=True, encoding="utf-8", errors="replace",
            ) as child:
                assert child.stdout is not None
                for line in child.stdout:
                    print(line, end="", flush=True)
                    log.write(line)
                code = child.wait()
        text = (evidence / f"{stage}.log").read_text(encoding="utf-8")
        if code:
            raise RuntimeError(f"{stage} exited with {code}; see verification/{stage}.log")
        result[stage] = "passed"
        return text

    try:
        os.environ["PIXSCRUB_REQUIRE_EXIFTOOL"] = "1"
        tests = run("tests", [
            "cargo", "test", "--locked",
            "--target", target, "--", "--color", "never", "--format", "pretty",
            "--show-output",
        ])
        result["tests"] = "failed: required test missing"
        confirmed = [name for name in required if re.search(
            rf"^test {re.escape(name)} \.\.\. ok$", tests, re.MULTILINE
        )]
        result["confirmed_tests"] = confirmed
        missing = sorted(set(required) - set(confirmed))
        if missing:
            raise RuntimeError(f"Required tests did not execute successfully: {missing}")
        result["tests"] = "passed"
        run("release", [
            "cargo", "build", "--locked", "--release", "--target", target,
        ])
        run("archive_smoke", [sys.executable, "scripts/release.py", "--target", target])
        result["archives"] = sorted(path.name for path in (ROOT / "dist").iterdir())
    finally:
        (evidence / "result.json").write_text(
            json.dumps(result, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        summary = (
            f"### {target}\n\nHost: {host}; {platform.machine()}\n\n"
            f"Tests: {result['tests']}; release: {result['release']}; "
            f"extracted archive via PATH: {result['archive_smoke']}\n\n"
            "Windows console Ctrl+C: **not tested**. PID termination by timeout "
            "does not establish console cancellation.\n\n"
            f"Confirmed required tests: {', '.join(result['confirmed_tests']) or 'none'}\n"
        )
        (evidence / "REPORT.md").write_text(summary, encoding="utf-8")
        if step_summary := os.environ.get("GITHUB_STEP_SUMMARY"):
            with Path(step_summary).open("a", encoding="utf-8") as output:
                output.write(summary)


if __name__ == "__main__":
    main()
