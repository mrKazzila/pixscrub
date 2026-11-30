"""Package a native release binary, then verify the extracted executable via PATH."""

import argparse
import hashlib
import json
import os
import platform
import shutil
import subprocess
import tarfile
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TARGETS = {
    "aarch64-apple-darwin": ("Darwin", "arm64", "macos-aarch64", "pixscrub"),
    "x86_64-unknown-linux-gnu": ("Linux", "x86_64", "ubuntu-24.04-x86_64", "pixscrub"),
    "x86_64-pc-windows-msvc": ("Windows", "AMD64", "windows-x86_64", "pixscrub.exe"),
}


def run(*args: str, expected: int = 0) -> subprocess.CompletedProcess[str]:
    result = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", check=False)
    if result.returncode != expected:
        raise RuntimeError(f"{args}: exit {result.returncode}\n{result.stdout}\n{result.stderr}")
    return result


def smoke(archive: Path, binary: str) -> None:
    # ExifTool stays on the inherited PATH; the unpacked pixscrub must take precedence.
    with tempfile.TemporaryDirectory(prefix="pixscrub release ") as temporary:
        root = Path(temporary)
        extracted = root / "bin с пробелом"
        extracted.mkdir()
        if archive.suffix == ".zip":
            with zipfile.ZipFile(archive) as bundle:
                bundle.extractall(extracted)
        else:
            with tarfile.open(archive) as bundle:
                bundle.extractall(extracted, filter="data")
        work = root / "другая папка"
        work.mkdir()
        old_path, old_cwd = os.environ["PATH"], Path.cwd()
        try:
            os.environ["PATH"] = str(extracted) + os.pathsep + old_path
            os.chdir(work)
            resolved = shutil.which("pixscrub")
            if resolved is None or Path(resolved).resolve() != (extracted / binary).resolve():
                raise RuntimeError(f"PATH resolved the wrong executable: {resolved}")
            print(run("pixscrub", "--help").stdout)
            print("ExifTool:", run("exiftool", "-ver").stdout.strip())
            source = work / "фото с пробелом.jpg"
            original = (ROOT / "tests/fixtures/clean.jpg").read_bytes()
            source.write_bytes(original)
            title = "Проверка release title"
            tagged = work / "теги результат"
            cleaned = work / "очищенный результат"
            tagged.mkdir()
            # Exercise successful replacement of an existing destination and report.
            (tagged / source.name).write_bytes(b"old destination")
            (tagged / "pixscrub_report.json").write_text("old report", encoding="utf-8")
            run("pixscrub", "tag", str(source), "--out", str(tagged),
                "--tag", f"XMP:Title={title}", "--workers", "4")
            report = json.loads((tagged / "pixscrub_report.json").read_text(encoding="utf-8"))
            assert report["stats"]["ok"] == 1 and report["stats"]["errors"] == 0
            rows = json.loads(run("pixscrub", "inspect", str(tagged / source.name),
                                  "--json").stdout)
            assert rows[0]["status"] == "ok"
            assert rows[0]["metadata"]["XMP-dc:Title"] == title, rows
            cleaned.mkdir()
            destination = cleaned / source.name
            destination.write_bytes(b"old clean destination")
            run("pixscrub", "clean", str(tagged / source.name), "--out", str(cleaned))
            rows = json.loads(run("pixscrub", "inspect", str(destination), "--json").stdout)
            assert rows[0]["status"] == "ok"
            assert "XMP-dc:Title" not in rows[0]["metadata"], rows
            # A real ExifTool failure must leave the old destination intact.
            bad = work / "сломанный файл.jpg"
            bad.write_bytes(b"not an image")
            old = cleaned / bad.name
            old.write_bytes(b"keep old DST")
            for command in ("tag", "clean"):
                extra = ["--tag", "XMP:Title=x"] if command == "tag" else []
                run("pixscrub", command, str(bad), "--out", str(cleaned), *extra, expected=1)
                assert old.read_bytes() == b"keep old DST"
            assert source.read_bytes() == original
            assert not list(work.rglob(".tmp.*"))
            # Keep only the extracted binary on PATH. Resolve pixscrub by name
            # again and require the platform's missing-tool installation hint.
            os.environ["PATH"] = str(extracted)
            assert "Usage:" in run("pixscrub", "--help").stdout
            hint = {
                "Linux": "sudo apt install libimage-exiftool-perl",
                "Windows": "exiftool(-k).exe to exiftool.exe",
                "Darwin": "brew install exiftool",
            }[platform.system()]
            for command in ("tag", "inspect", "clean"):
                extra = ["--tag", "XMP:Title=x"] if command == "tag" else []
                missing_out = work / f"missing-tool-{command}"
                missing = run("pixscrub", command, str(source), "--out",
                              str(missing_out), *extra, expected=1)
                assert "pixscrub could not find exiftool in PATH" in missing.stderr
                assert "File processing has not started" in missing.stderr
                assert hint in missing.stderr, missing.stderr
                assert not missing_out.exists()
            assert source.read_bytes() == original
            print("PASS: PATH invocation, --help, real ExifTool tag/inspect/clean, "
                  "Unicode filename, missing ExifTool hint and preserved source/DST")
            print(f"PASS packaged binary: {platform.platform()} / {platform.machine()}")
        finally:
            os.chdir(old_cwd)
            os.environ["PATH"] = old_path


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--target", choices=TARGETS, required=True)
    parser.add_argument("--output-dir", type=Path, default=ROOT / "dist")
    args = parser.parse_args()
    system, machine, label, binary = TARGETS[args.target]
    if (platform.system(), platform.machine().lower()) != (system, machine.lower()):
        raise RuntimeError("Release packaging must run on the native target OS/architecture")
    output = args.output_dir.resolve()
    output.mkdir(parents=True, exist_ok=True)
    source = ROOT / "target" / args.target / "release" / binary
    suffix = ".zip" if system == "Windows" else ".tar.gz"
    archive = output / f"pixscrub-{label}-{args.target}{suffix}"
    with tempfile.TemporaryDirectory() as temporary:
        staging = Path(temporary)
        shutil.copy2(source, staging / binary)
        (staging / binary).chmod(0o755)
        distro = platform.freedesktop_os_release()["PRETTY_NAME"] if system == "Linux" else ""
        (staging / "BUILD.txt").write_text(
            f"Target: {args.target}\nBuild OS: {platform.platform()}\n"
            f"Distribution: {distro}\n"
            f"Architecture: {platform.machine()}\n"
            f"{run('rustc', '-Vv').stdout}\n{run('exiftool', '-ver').stdout}",
            encoding="utf-8",
        )
        if system == "Windows":
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as bundle:
                for path in staging.iterdir():
                    bundle.write(path, path.name)
        else:
            with tarfile.open(archive, "w:gz") as bundle:
                for path in staging.iterdir():
                    bundle.add(path, arcname=path.name)
    smoke(archive, binary)
    digest = hashlib.sha256(archive.read_bytes()).hexdigest()
    archive.with_name(archive.name + ".sha256").write_text(
        f"{digest}  {archive.name}\n", encoding="utf-8"
    )
    print(f"Verified archive: {archive}\nSHA256: {digest}")


if __name__ == "__main__":
    main()
