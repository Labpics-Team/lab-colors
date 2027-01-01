#!/usr/bin/env python3
"""Verify the shipped nominal sRGB8 table or reproduce it from a published edition."""
import argparse
import hashlib
import json
import subprocess
import sys
import tempfile
import tomllib
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from http.client import IncompleteRead
from pathlib import Path
from urllib.error import URLError
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[1]
CORE = Path("crates/labcolors-core")
CONTRACT = CORE / "contracts/clean-set-srgb8-v2"
RECEIPT = CONTRACT / "receipt-v2.json"
PIN = CONTRACT / "receipt-v2.sha256"
SOURCE = Path("proof/clean-set-srgb8/v2")
FROZEN_V2 = "e0a75149e0499943535499bfbf29a4b509339b78"
PUBLIC = "https://raw.githubusercontent.com/Labpics-Team/lab-colors"
CODEC_PATH = CONTRACT / "point-clean-set-srgb8-column-rle-v1.bin"
RATINGS = Path("primary/colors-sato-input-identity-20261002")


def digest(data):
    return hashlib.sha256(data).hexdigest()


def check(value, message):
    if not value:
        raise ValueError(message)


def checked(data, record):
    check(len(data) == record["bytes"] and digest(data) == record["sha256"], record["path"])
    return data


def product(root):
    data = (root / RECEIPT).read_bytes()
    pin = f"{digest(data)}  {RECEIPT.name}\n".encode()
    check((root / PIN).read_bytes() == pin, str(PIN))
    receipt = json.loads(data)
    check(receipt["schema"] == "labcolors-exact-point-clean-set-product-receipt/2", "receipt schema")
    entries = receipt["artifacts"] + receipt["license_scope"]["legal_files"]
    required = {
        "runtime_codec": CODEC_PATH, "srgb_decode_source": CORE / "src/spaces/srgb/gamma_data.rs",
        "srgb_matrix_source": CORE / "src/spaces/srgb.rs", "attribution_notice": CORE / "NOTICE.md",
        "cc_by_4_0_text": CORE / "LICENSES/CC-BY-4.0.txt",
        "cc_by_sa_4_0_text": CORE / "LICENSES/CC-BY-SA-4.0.txt", "mit_text": Path("LICENSE"),
    }
    check(len(entries) == len(required) and
          {r["role"]: Path(r["path"]) for r in entries} == required, "shipped scientific data and licenses")
    for item in entries:
        checked((root / item["path"]).read_bytes(), item)
    contract = receipt["runtime_contract"]
    checked((root / CODEC_PATH).read_bytes(), dict(contract["codec"], path=CODEC_PATH))
    check(contract["domain_points"] == 256 ** 3 and contract["raw"]["bytes"] == 256 * 256 * 2,
          "nominal sRGB8 domain")
    license_id = receipt["license_scope"]["core_package_spdx"]
    manifest = tomllib.loads((root / CORE / "Cargo.toml").read_text("utf-8"))
    check(manifest["package"]["license"] == license_id, "core Cargo SPDX")
    return receipt


def check_package(root, package):
    receipt = product(root)
    for name in [str(PIN), str(RECEIPT)] + [
        item["path"] for item in receipt["artifacts"] + receipt["license_scope"]["legal_files"]
    ]:
        path = Path(name)
        dest = package / (path.relative_to(CORE) if path != Path("LICENSE") else path)
        check(dest.read_bytes() == (root / path).read_bytes(), str(dest))
    manifest = tomllib.loads((package / "Cargo.toml").read_text("utf-8"))
    check(manifest["package"]["license"] == receipt["license_scope"]["core_package_spdx"], "Cargo SPDX")


def published(commit, name):
    for attempt in range(3):
        try:
            with urlopen(f"{PUBLIC}/{commit}/{SOURCE.as_posix()}/{name}", timeout=90) as response:
                return response.read()
        except (URLError, IncompleteRead, TimeoutError):
            if attempt == 2:
                raise


def verified_source(read, dest, release_sha):
    data = read("release-v2.json")
    check(digest(data) == release_sha, "scientific release SHA-256")
    release = json.loads(data)
    capsule = release["proof_capsule"]
    manifest = json.loads(checked(read(capsule["manifest"]),
                                  dict(capsule, path=capsule["manifest"])))

    dest.mkdir()

    def copy(item):
        name = item["path"]
        target = dest / name
        check(not Path(name).anchor and ".." not in Path(name).parts, name)
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(checked(read(name), item))

    # Only stages consumed by the current derivation. The previous edition and
    # its before/after comparison remain in the published release.
    inputs = [item for item in manifest["files"]
              if item["path"].startswith(("primary/", "audits/", "geometry/"))
              or item["path"] == "audit_primary_inputs.py"]
    with ThreadPoolExecutor(max_workers=6) as pool:
        list(pool.map(copy, inputs))
    return release


def encode(raw):
    check(len(raw) == 256 * 256 * 2, "256 × 256 blue intervals")
    records = bytearray()
    offsets = bytearray()
    for green in range(256):
        offsets.extend((len(records) // 3).to_bytes(2, "big"))
        previous = None
        for red in range(256):
            idx = 2 * (256 * red + green)
            pair = raw[idx:idx + 2]
            check(pair[0] <= pair[1] or pair == b"\xff\x00", "blue interval")
            if pair != previous:
                records.extend((red, *pair))
                previous = pair
    offsets.extend((len(records) // 3).to_bytes(2, "big"))
    return b"LPCC\x01\x01\x00\x00" + offsets + records


def derive(root, read, output, release_sha):
    capsule = output / "source"
    release = verified_source(read, capsule, release_sha)
    for name in (RATINGS / "primary/original-sato-data.zip", RATINGS / "STIMULUS-JOIN.json"):
        check((root / "data/sato" / name.name).read_bytes() == (capsule / name).read_bytes(), str(name))
    for left, right in (
        ("audits/bridge/input/bridge.json", "geometry/input/bridge.json"),
        ("audits/join/input/STIMULUS-JOIN.json", "geometry/input/join.json"),
        ("audits/join/input/article.xml", RATINGS / "primary/article.xml"),
        ("audits/join/input/original-sato-data.zip", RATINGS / "primary/original-sato-data.zip"),
    ):
        check((capsule / left).read_bytes() == (capsule / right).read_bytes(), f"{left} differs from {right}")
    bridge = json.loads((capsule / "geometry/input/bridge.json").read_bytes())
    for item in bridge["bindings"]:
        check(digest((root / item["path"]).read_bytes()) == item["sha256"], item["path"])
    stages = {
        "primary": ["audit_primary_inputs.py", "--archive", capsule / "primary", "--capsule",
                    capsule / "geometry", "--output", output / "primary/result.json"],
        "bridge": ["audits/bridge/audit_bridge.py", output / "bridge"],
        "join": ["audits/join/audit_join.py", output / "join"],
        "geometry": ["geometry/verify_exact_v2.py", output / "geometry"],
    }
    for stage, (script, *args) in stages.items():
        (output / stage).mkdir()
        subprocess.run([sys.executable, "-I", "-B", capsule / script, *args],
                       cwd=capsule, stdout=subprocess.DEVNULL, check=True)
        print(f"{stage} OK", flush=True)
    raw = (output / "geometry/derived.raw").read_bytes()
    codec = encode(raw)
    contract = release["runtime_contract"]
    checked(raw, dict(contract["raw"], path="derived.raw"))
    checked(codec, dict(contract["codec"], path="encoded table"))
    geometry = json.loads((output / "geometry/result.json").read_bytes())
    check(geometry["cube_points"] == contract["domain_points"], "RGB census")
    check(geometry["cube_outcomes"]["accepted"] == contract["accepted_points"], "accepted RGB")
    return release, codec


def edition_commit(receipt):
    research = receipt["research"]
    # The original authority descriptor identifies the research repository.
    # Its public, byte-identical edition has a different Git object ID.
    if research["repository"] == "https://github.com/Labpics-Team/agents-config":
        return FROZEN_V2
    return research["commit"]


def update(root, receipt, commit, output):
    check(len(commit) == 40 and all(c in "0123456789abcdef" for c in commit), "public git commit")
    read = partial(published, commit)
    release_sha = digest(read("release-v2.json"))
    release, codec = derive(root, read, output, release_sha)
    previous = receipt["research"]["release_sha256"]
    if previous != release_sha or edition_commit(receipt) != commit:
        receipt["research"] = {
            "repository": "https://github.com/Labpics-Team/lab-colors",
            "object_format": "sha1", "commit": commit,
            "release_path": f"{SOURCE.as_posix()}/release-v2.json", "release_sha256": release_sha,
        }
    # Updating an edition changes data. A different classifier or admission
    # requires implementing its behavior in Rust and choosing its license.
    check(receipt["admission"] == release["admission"], "unsupported admission")
    current, updated = receipt["runtime_contract"], release["runtime_contract"]
    for key in ("domain_id", "neutral_axis_id", "law_id"):
        check(current[key] == updated[key], f"unsupported {key}")
    for key in ("codec", "raw"):
        check(current[key]["id"] == updated[key]["id"], f"unsupported {key}")
    for key in ("excluded_claims", "release_id", "runtime_contract"):
        receipt[key] = release[key]
    for item in receipt["artifacts"] + receipt["license_scope"]["legal_files"]:
        data = codec if item["role"] == "runtime_codec" else (root / item["path"]).read_bytes()
        item.update(bytes=len(data), sha256=digest(data))
    encoded = (json.dumps(receipt, indent=2, sort_keys=True) + "\n").encode()
    files = {CODEC_PATH: codec, RECEIPT: encoded, PIN: f"{digest(encoded)}  {RECEIPT.name}\n".encode()}
    if previous != release_sha:
        # The fixed-width Rust selector and the two runnable protocol examples
        # are public consumers of the published ID.
        def rust_bytes(sha):
            values = [f"0x{v:02x}" for v in bytes.fromhex(sha)]
            return "".join("    " + ", ".join(values[i:i + 16]) + ",\n" for i in (0, 16)).encode()
        classifier = CORE / "src/clean_set.rs"
        original = (root / classifier).read_bytes()
        check(original.count(rust_bytes(previous)) == 1, "current public release selector")
        files[classifier] = original.replace(rust_bytes(previous), rust_bytes(release_sha))
        examples = Path("crates/labcolors-evaluate-cli/examples")
        for name in ("declared-point.json", "rejected-point.json"):
            path = examples / name
            original = (root / path).read_bytes()
            check(original.count(previous.encode()) == 1, str(path))
            files[path] = original.replace(previous.encode(), release_sha.encode())
    for path, data in files.items():
        if (root / path).read_bytes() != data:
            (root / path).write_bytes(data)
            print(path)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    modes = parser.add_subparsers(dest="mode", required=True)
    for name in ("product", "full", "core-package", "update"):
        command = modes.add_parser(name)
        command.add_argument("--product-root", "--source-root", type=Path, default=ROOT)
        if name == "full":
            command.add_argument("--source", type=Path, help="local directory of the published edition")
        if name == "update":
            command.add_argument("--commit", required=True, help="public commit publishing this edition")
        if name == "core-package":
            command.add_argument("--package-root", type=Path, required=True)
    args = parser.parse_args()
    root = args.product_root.resolve()
    if args.mode == "core-package":
        check_package(root, args.package_root)
    elif args.mode == "update":
        with tempfile.TemporaryDirectory() as temporary:
            update(root, json.loads((root / RECEIPT).read_bytes()), args.commit, Path(temporary))
    else:
        receipt = product(root)
        if args.mode == "full":
            with tempfile.TemporaryDirectory() as temporary:
                work = Path(temporary)
                read = partial(published, edition_commit(receipt))
                if args.source:
                    read = lambda name: (args.source / name).read_bytes()
                release, codec = derive(root, read, work, receipt["research"]["release_sha256"])
                for key in ("admission", "excluded_claims", "release_id", "runtime_contract"):
                    check(release[key] == receipt[key], key)
                runtime, = [r for r in receipt["artifacts"] if r["role"] == "runtime_codec"]
                check(codec == (root / runtime["path"]).read_bytes(), "runtime codec")
                print(f'{release["runtime_contract"]["accepted_points"]} accepted; codec SHA-256 {digest(codec)}')
    print(f"{args.mode} OK")


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError, subprocess.SubprocessError, IncompleteRead) as error:
        sys.exit(f"clean-set: {error}")
