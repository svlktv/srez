import json
import shutil
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

setup = Path(__file__).resolve().parent
root = setup.parent
ffmpeg, ffmpeg_source, app_exe = (Path(arg).resolve() for arg in sys.argv[1:])
app = root / "srez"
payload = setup / "payload"
payload.mkdir(exist_ok=True)
for path, name in [(ffmpeg, "ffmpeg.exe"), (app_exe, "Srez.exe")]:
    target = payload / name
    if path != target:
        shutil.copyfile(path, target)
readme = (app / "README.txt").read_text(encoding="utf-8").replace(
    "Распакуй архив и запусти Srez.exe. Оставь ffmpeg.exe в той же папке.",
    "Открой Срез через меню «Пуск». В папке программы рядом с Srez.exe лежит ffmpeg.exe.",
)
(payload / "Readme.txt").write_bytes(("\ufeff" + readme.replace("\n", "\r\n")).encode("utf-8"))
with zipfile.ZipFile(payload / "Srez-Sources.zip", "w", zipfile.ZIP_DEFLATED, 7, strict_timestamps=False) as source:
    source.write(root / "LICENSE", "Source/LICENSE")
    source.write(ffmpeg_source, f"Source/FFmpeg/{ffmpeg_source.name}")
    source.write(root / "scripts/build-ffmpeg.sh", "Source/FFmpeg/build-ffmpeg.sh")
    with tarfile.open(ffmpeg_source) as archive:
        for name in ("COPYING.LGPLv2.1", "COPYING.LGPLv3", "LICENSE.md"):
            path = next(p for p in archive.getmembers() if p.name.count("/") == 1 and p.name.endswith(f"/{name}"))
            source.writestr(f"Licenses/FFmpeg/{name}", archive.extractfile(path).read())
    source.write(root / "srez-ui/assets/fonts/OFL.txt", "Licenses/Golos Text/OFL.txt")
    existing = set(source.namelist())
    for project in [setup, app]:
        metadata = json.loads(subprocess.check_output([
            "cargo", "metadata", "--locked", "--offline", "--format-version", "1",
            "--manifest-path", str(project / "Cargo.toml"),
            "--filter-platform", "x86_64-pc-windows-gnullvm",
        ], text=True))
        for package in metadata["packages"]:
            if package["source"] is None:
                continue
            folder = Path(package["manifest_path"]).parent
            name = f'{package["name"]}-{package["version"]}'
            for file in sorted(folder.iterdir()):
                if file.is_file() and file.name.upper().startswith(("LICENSE", "LICENCE", "COPYING", "NOTICE", "COPYRIGHT", "UNLICENSE")):
                    entry = f"Licenses/Rust/{name}/{file.name}"
                    if entry not in existing:
                        source.write(file, entry)
                        existing.add(entry)
    for project, files in [
        (app, ["Cargo.toml", "Cargo.lock", "build.rs", "README.txt"]),
        (setup, ["Cargo.toml", "Cargo.lock", "build.rs", "srez.wxs", "Shortcut.idt", "_ForceCodepage.idt", "make-msi.sh", "stage.py"]),
        (root / "srez-ui", ["Cargo.toml"]),
    ]:
        paths = [project / file for file in files]
        paths += [file for directory in ("src", "assets") for file in sorted((project / directory).rglob("*")) if file.is_file()]
        for file in paths:
            source.write(file, f"Source/{file.relative_to(root).as_posix()}")
