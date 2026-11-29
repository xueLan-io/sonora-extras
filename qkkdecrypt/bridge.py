"""GPLv3. File-based protocol for the separately packaged QQKWK backend."""
from __future__ import annotations

import contextlib
import hashlib
import json
import os
from pathlib import Path
import shutil
import sys
import re

BASE = Path(getattr(sys, "_MEIPASS", Path(__file__).resolve().parent))
sys.path.insert(0, str(BASE / "vendor"))

PLATFORMS = {
    ".mflac": "qq", ".mgg": "qq", ".mmp4": "qq", ".kwm": "kuwo",
    ".kgm": "kugou", ".kgma": "kugou", ".kgg": "kugou", ".vpr": "kugou", ".ncm": "netease",
}


def digest(path: Path) -> str:
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def write_json(path: Path, value: dict) -> None:
    temporary = path.with_suffix(path.suffix + ".tmp")
    with temporary.open("w", encoding="utf-8") as stream:
        json.dump(value, stream, ensure_ascii=False)
        stream.flush()
        os.fsync(stream.fileno())
    os.replace(temporary, path)


def platform_for(path: Path) -> str:
    name = path.name.lower()
    if name.endswith((".kgm.flac", ".vpr.flac")):
        return "kugou"
    if path.suffix.lower() not in PLATFORMS:
        raise ValueError("不支持的加密格式；支持 mflac/mgg/mmp4/kwm/kgm/kgma/kgg/vpr/ncm")
    return PLATFORMS[path.suffix.lower()]


def publish(source: Path, target: Path) -> Path:
    """Never replace an existing audio file, including a user-edited result."""
    if target.exists():
        if digest(source) == digest(target):
            return target
        stem, suffix = target.stem, target.suffix
        for index in range(2, 10001):
            candidate = target.with_name(f"{stem} ({index}){suffix}")
            if not candidate.exists():
                target = candidate
                break
            if digest(source) == digest(candidate):
                return candidate
        else:
            raise ValueError("同名文件过多，请更换输出文件夹")
    try:
        if os.name == "nt":
            # Windows rename is atomic, non-replacing, and works on FAT/exFAT too.
            os.rename(source, target)
        else:
            os.link(source, target)
    except FileExistsError:
        if digest(source) != digest(target):
            raise ValueError("输出文件冲突，请更换输出文件夹")
    return target


def copy_sidecars(source: Path, output: Path) -> None:
    for suffix in (".lrc", ".yrc", ".qrc", ".ttml", ".sonora.lyrics.json", ".sonora.cover"):
        original = Path(str(source) + suffix) if suffix.startswith(".sonora.") else source.with_suffix(suffix)
        target = Path(str(output) + suffix) if suffix.startswith(".sonora.") else output.with_suffix(suffix)
        if original.is_file() and not target.exists():
            # A sidecar is optional; an unwritable copy must not lose valid audio.
            try:
                with original.open("rb") as inp, target.open("xb") as out:
                    shutil.copyfileobj(inp, out)
            except OSError:
                pass


def readable_name(audio: Path, source: Path, fallback: str) -> str:
    """Prefer real tags; never expose task ids as song/folder names."""
    title, artist = "", ""
    try:
        import mutagen
        tags = mutagen.File(audio, easy=True)
        if tags:
            title = str((tags.get("title") or [""])[0]).strip()
            artist = str((tags.get("artist") or [""])[0]).strip()
    except Exception:
        pass
    name = f"{artist} - {title}" if artist and title else title or fallback or source.stem
    name = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", Path(name).name).strip(" .")[:160]
    if not name or re.fullmatch(r"(?:[a-f0-9-]{24,}|\d{12,})", name, re.I):
        name = re.sub(r'[<>:"/\\|?*\x00-\x1f]', "_", source.stem).strip(" .")[:160] or "未命名歌曲"
        if re.fullmatch(r"(?:[a-f0-9-]{24,}|\d{12,})", name, re.I):
            name = "未命名歌曲"
    if name.split(".")[0].upper() in {"CON", "PRN", "AUX", "NUL", *(f"COM{i}" for i in range(1,10)), *(f"LPT{i}" for i in range(1,10))}:
        name = "_" + name
    return name


def archive_source(source: Path, root: Path) -> None:
    # 输出目录即源文件所在目录（动态输出模式）：解密产物与加密源并存，无需再归档一份。
    if source.parent == root:
        return
    directory = root / "源文件"
    directory.mkdir(exist_ok=True)
    # Copy, don't move: external clients and the user's original folder stay valid.
    target = directory / source.name
    if source.resolve() == target.resolve():
        return
    temporary = directory / (".copy-" + digest(source)[:16])
    try:
        shutil.copyfile(source, temporary)
        publish(temporary, target)
    finally:
        temporary.unlink(missing_ok=True)


def decrypt(request: dict) -> dict:
    from src.Infrastructure.platforms.registry import build_platform_adapter

    source = Path(request["source"]).resolve(strict=True)
    output_root = Path(request["output_dir"]).resolve(strict=True)
    work = Path(request["work_dir"]).resolve(strict=True)
    platform = platform_for(source)
    source_hash = digest(source)
    destination = output_root
    metadata = output_root / ".sonora-decrypt"
    metadata.mkdir(exist_ok=True)
    manifest = metadata / (source_hash + ".json")
    # Read legacy cache too. New files always use the flat, readable layout.
    old_manifest = output_root / source_hash / "sonora-decrypt.json"
    cached_manifest = manifest if manifest.is_file() else old_manifest
    archive_source(source, output_root)
    if cached_manifest.is_file():
        try:
            cached = json.loads(cached_manifest.read_text(encoding="utf-8"))
            name = str(cached["filename"])
            if Path(name).name == name and name not in {".", ".."}:
                output = (destination if cached_manifest == manifest else old_manifest.parent) / name
                if cached["source_sha256"] == source_hash and output.is_file() and digest(output) == cached["audio_sha256"]:
                    copy_sidecars(source, output)
                    return {"output": str(output), "reused": True, "platform": platform}
        except (OSError, ValueError, KeyError, TypeError):
            pass

    adapter = build_platform_adapter(platform)
    settings = {"timeout_sec": 15}
    valid, reason = adapter.validate_runtime(settings)
    if not valid:
        messages = {"qq": "请先启动并登录 QQ 音乐，再重试", "kuwo": "请先启动并登录酷我音乐，再重试"}
        raise ValueError(messages.get(platform, reason or "解密运行条件未满足"))
    staged = work / "input"
    staged.mkdir()
    staged_source = staged / source.name
    shutil.copyfile(source, staged_source)
    decoded = work / "decoded"
    logs = work / "logs"
    decoded.mkdir()
    logs.mkdir()
    result = adapter.decrypt_one(staged_source, decoded, settings, log_dir=logs)
    audio = Path(result["output_path"]).resolve(strict=True)
    if not audio.is_relative_to(work) or audio.stat().st_size < 16:
        raise ValueError("后台未生成有效音频文件")
    # Keep the actual container: upstream format policies are for optional transcoding.
    extension = str(result.get("detected_container", "bin")).lower().lstrip(".")
    if extension not in {"flac", "ogg", "wav", "mp3", "m4a", "aac", "ape"}:
        raise ValueError("无法识别解密后的音频容器")
    if digest(source) != source_hash:
        raise ValueError("原文件在解密期间改变，请重试")
    # Work may be on another volume when the user chooses an export folder.
    staging = destination / (".publish-" + work.name)
    shutil.copyfile(audio, staging)
    try:
        basename = readable_name(audio, source, adapter.output_basename(source))
        output = publish(staging, destination / f"{basename}.{extension}")
    finally:
        staging.unlink(missing_ok=True)
    copy_sidecars(source, output)
    write_json(manifest, {"source_sha256": source_hash, "audio_sha256": digest(output), "filename": output.name, "platform": platform})
    return {"output": str(output), "reused": False, "platform": platform}


def main() -> int:
    if len(sys.argv) == 2 and sys.argv[1] == "--health":
        import frida, ncmdump, mutagen
        # Import all adapters so missing bundled modules fail before a release is shipped.
        from src.Infrastructure.platforms.registry import build_platform_adapter
        for platform in ("qq", "kuwo", "kugou", "netease"):
            build_platform_adapter(platform)
        print(json.dumps({"ok": True, "protocol": 1, "frida": frida.__version__}))
        return 0
    if len(sys.argv) != 3:
        return 2
    result_path = Path(sys.argv[2])
    try:
        request = json.loads(Path(sys.argv[1]).read_text(encoding="utf-8"))
        with contextlib.redirect_stdout(sys.stderr):
            result = decrypt(request)
        write_json(result_path, {"ok": True, **result})
        return 0
    except Exception as error:
        write_json(result_path, {"ok": False, "error": str(error) or type(error).__name__})
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
