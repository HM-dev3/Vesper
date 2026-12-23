import hashlib
import pathlib
import sys
import zipfile

output = pathlib.Path(sys.argv[1])
parts = [
    ("jni/arm64-v8a/libgojni.so", pathlib.Path(sys.argv[2])),
    ("jni/armeabi-v7a/libgojni.so", pathlib.Path(sys.argv[3])),
    ("jni/x86_64/libgojni.so", pathlib.Path(sys.argv[4])),
]
provenance = pathlib.Path(sys.argv[5])

base = zipfile.ZipFile(parts[0][1])
tmp = output.with_suffix(".tmp")
with zipfile.ZipFile(tmp, "w", zipfile.ZIP_DEFLATED, compresslevel=9) as dst:
    for info in base.infolist():
        if info.filename.startswith("jni/"):
            continue
        dst.writestr(info, base.read(info.filename))
    for entry, part in parts:
        with zipfile.ZipFile(part) as z:
            dst.writestr(entry, z.read(entry))
base.close()
tmp.replace(output)

with zipfile.ZipFile(output) as z:
    assert z.testzip() is None
    names = z.namelist()
    for entry, _ in parts:
        assert entry in names, entry
    assert "classes.jar" in names

digest = hashlib.sha256(output.read_bytes()).hexdigest()
size = output.stat().st_size
text = provenance.read_text(encoding="utf-8-sig").splitlines()
lines = [f"{digest}  libbox.aar", f"size={size}"]
lines += [line for line in text[1:] if not line.startswith("size=") and not line.endswith("libbox.aar")]
provenance.write_text("\n".join(lines) + "\n", encoding="utf-8")
print(f"libbox.aar sha256={digest} size={size}")
