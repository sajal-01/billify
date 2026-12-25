"""Stage Google's versioned C ABI release alongside Tauri-generated JNI libraries."""
import filecmp
import hashlib
import os
import shutil
import struct
import tempfile
import time
from pathlib import Path
from urllib.request import urlopen
from zipfile import ZipFile

root = Path(__file__).resolve().parents[1] / "src-tauri/native/litert/android"
digest = "0868ebc7862bd75dba0199458b03f6cf8daeffb64024ecaef29c763ab1a5157d"
url = "https://github.com/google-ai-edge/LiteRT-LM/releases/download/v0.20.1/litert_lm_c_api-1.1.0.zip"
cache = Path(tempfile.gettempdir()) / "gintee-litert-0.20.1-c-api.zip"


def verified(path):
    with path.open("rb") as source:
        return hashlib.file_digest(source, "sha256").hexdigest() == digest


def verify_android_elf(stream, abi):
    header = stream.read(64)
    machine = {"arm64-v8a": 183, "x86_64": 62}[abi]
    if len(header) != 64 or header[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<H", header, 18)[0] != machine:
        raise ValueError(f"Invalid LiteRT-LM ELF for {abi}")
    offset = struct.unpack_from("<Q", header, 32)[0]
    entry_size, entries = struct.unpack_from("<HH", header, 54)
    if entry_size != 56:
        raise ValueError(f"Invalid LiteRT-LM program headers for {abi}")
    stream.seek(offset)
    loads = 0
    for _ in range(entries):
        segment_type, _, file_offset, address, _, _, _, alignment = struct.unpack("<IIQQQQQQ", stream.read(entry_size))
        if segment_type == 1:  # PT_LOAD
            loads += 1
            if alignment < 16384 or (address - file_offset) % 16384:
                raise ValueError(f"LiteRT-LM PT_LOAD is not 16 KB compatible for {abi}")
    if loads == 0:
        raise ValueError(f"LiteRT-LM has no loadable segments for {abi}")


def replace_with_retry(staged, target):
    # Windows readers can temporarily prevent an atomic rename or replacement.
    for delay in (0.1, 0.2, 0.4, 0.8, 1.6):
        try:
            os.replace(staged, target)
            return
        except PermissionError as error:
            if getattr(error, "winerror", None) not in (5, 32, 33):
                raise
            time.sleep(delay)
    os.replace(staged, target)


if not cache.exists() or not verified(cache):
    with tempfile.TemporaryDirectory(dir=cache.parent) as temp:
        downloaded = Path(temp) / cache.name
        with downloaded.open("wb") as dest, urlopen(url, timeout=120) as response:
            shutil.copyfileobj(response, dest)
        if not verified(downloaded):
            raise SystemExit("LiteRT-LM release digest mismatch")
        replace_with_retry(downloaded, cache)

with ZipFile(cache) as archive:
    files = {f"lib/{arch}/liblitert-lm.so": root / "jniLibs" / abi / "liblitert-lm.so"
             for arch, abi in [("android_arm64", "arm64-v8a"), ("android_x86_64", "x86_64")]}
    for name in archive.namelist():
        if name == "LICENSE" or (name.startswith("licenses/") and not name.endswith("/")):
            files[name] = root / "assets/litert-notices" / name
    for name, target in files.items():
        target.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=target.parent) as temp:
            staged = Path(temp) / target.name
            with archive.open(name) as src, staged.open("wb") as dest:
                shutil.copyfileobj(src, dest)
            if target.suffix == ".so":
                with staged.open("rb") as src:
                    verify_android_elf(src, target.parent.name)
            # Leave byte-identical inputs in place on repeated Android builds.
            try:
                if filecmp.cmp(staged, target, shallow=False):
                    continue
            except FileNotFoundError:
                pass
            replace_with_retry(staged, target)
