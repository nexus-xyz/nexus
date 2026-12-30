#!/usr/bin/env python3
"""Write THIRD_PARTY_NOTICES.txt for the Rust engine, or verify it with --check.

Run `cargo fetch --locked` first. All dependency and license lookups are frozen.
"""

import argparse
import json
import re
import subprocess
import sys
import tomllib
from collections import defaultdict
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
NOTICES = HERE / "THIRD_PARTY_NOTICES.txt"
CARGO_ABOUT = "0.9.3"
LINE = "-" * 80
NOTICE_NAME = re.compile(r"(?i)^(copyright|notice|third[-_]?party|thirdpartynotices)")
LICENSE_NAME = re.compile(r"(?i)^(licen[cs]e|copying)(.*)$")
# Other LICENSE-<suffix> files cover bundled code, such as ring's BoringSSL.
STANDARD_SUFFIXES = {
    "",
    "mit",
    "apache",
    "apache2",
    "apache20",
    "zlib",
    "bsd",
    "bsd3clause",
    "isc",
    "unicode",
    "boost",
    "cc0",
    "0bsd",
    "gplv2",
    "apache20withllvmexception",
    "spdx",
}


def cargo_about(inputs):
    try:
        version = subprocess.check_output(["cargo-about", "--version"], text=True)
    except (OSError, subprocess.CalledProcessError):
        version = ""
    if CARGO_ABOUT not in version.split():
        sys.exit(f"Install cargo-about {CARGO_ABOUT} and put it on PATH.")
    cmd = [
        "cargo-about",
        "generate",
        "--frozen",
        "--fail",
        "--format",
        "json",
        "-c",
        HERE / "about.toml",
        "-m",
        ROOT / inputs["manifest"],
    ]
    for target in inputs["targets"]:
        cmd.extend(["--target", target])
    return json.loads(subprocess.check_output(cmd, cwd=ROOT))


def engine_crates(inputs):
    """Cargo metadata can unify features from other workspace members. Use the actual trees."""
    crates = set()
    for target in inputs["targets"]:
        tree = subprocess.check_output(
            [
                "cargo",
                "tree",
                "--frozen",
                "--manifest-path",
                inputs["manifest"],
                "--target",
                target,
                "-e",
                "normal",
                "--prefix",
                "none",
                "--format",
                "{p}",
            ],
            cwd=ROOT,
            encoding="utf-8",
        )
        for line in tree.splitlines():
            # {p} is 'name vVERSION' followed by an optional source and (*) marker.
            name, version, *_ = line.split()
            crates.add((name, version.removeprefix("v")))
    return crates


def crate(package):
    return package["name"], package["version"]


def first_party(package):
    return (
        package["source"] is None
        and ROOT / "vendor" not in Path(package["manifest_path"]).parents
    )


def extra_notices(package, inputs):
    """Keep notices, copyright files and every license file of an AND expression."""
    folder = Path(package["manifest_path"]).parent
    files = set(inputs["extra_files"].get(package["name"], []))
    every = " AND " in (package.get("license") or "")
    for path in folder.iterdir():
        if not path.is_file():
            continue
        if NOTICE_NAME.match(path.name):
            files.add(path.name)
        if match := LICENSE_NAME.match(path.name):
            suffix = re.sub(r"(?i)\.(txt|md)$", "", match[2])
            if (
                every
                or re.sub(r"[^a-z0-9]", "", suffix.lower()) not in STANDARD_SUFFIXES
            ):
                files.add(path.name)
    for name in sorted(files):
        yield name, (folder / name).read_text(encoding="utf-8")
    if notice := inputs["extra_notices"].get(package["name"]):
        yield "Bundled software", notice


def license_text(lic, package):
    """Keep the authors' notices when cargo-about returns a template or a source file."""
    text = lic["text"].replace("\r\n", "\n").replace("\r", "\n")
    if not lic["source_path"]:
        # Some license files include multiple terms that the scanner cannot identify.
        # For AND expressions extra_notices already includes every file.
        folder = Path(package["manifest_path"]).parent
        if " AND " not in (package.get("license") or ""):
            for name in (f"license-{lic['id'].lower()}", "LICENSE", "LICENSE.txt"):
                if (folder / name).is_file():
                    return (folder / name).read_text(encoding="utf-8")
    elif lic["source_path"].endswith((".rs", ".h")):
        # ring and schemars: the scanner returns the code after the license too.
        comments = re.findall(r"(?m)(?:^//[^\n]*\n)+|/\*[\s\S]*?\*/", text)
        notices = [c for c in comments if "Copyright" in c and "Permission" in c]
        if notices:
            return "\n".join(notices)
    return text


def generate(inputs):
    expected = engine_crates(inputs)
    data = cargo_about(inputs)
    packages = {
        crate(c["package"]): c["package"]
        for c in data["crates"]
        if crate(c["package"]) in expected
    }
    ours = {key for key, p in packages.items() if first_party(p)}
    wanted = inputs["first_party_license"]
    for key in sorted(ours):
        if packages[key].get("license") != wanted:
            sys.exit(f'{key[0]} must declare license = "{wanted}"')

    # Private Nexus crates have no license file of their own. Use the repository's
    # license, not cargo-about's template with an empty copyright line.
    licenses = defaultdict(set)
    licenses[
        (wanted, "Nexus engine crates", (ROOT / "LICENSE").read_text(encoding="utf-8"))
    ] = ours
    third_party = packages.keys() - ours
    for lic in data["licenses"]:
        for use in lic["used_by"]:
            key = crate(use["crate"])
            if key in third_party:
                text = license_text(lic, packages[key])
                licenses[(lic["id"], lic["name"], text)].add(key)
    missing = expected - set().union(*licenses.values())
    if missing:
        sys.exit(
            "Missing licenses: " + ", ".join(f"{n} {v}" for n, v in sorted(missing))
        )

    out = [
        "THIRD-PARTY SOFTWARE NOTICES AND INFORMATION",
        "",
        f"Nexus desktop engine (nexus-host). Rust crates: {len(expected)}.",
        f"Targets: {', '.join(inputs['targets'])}.",
        "Generated by engine-notices/notices.py from inputs.toml. Do not edit by hand.",
        LINE,
    ]
    for (identifier, title, text), used in sorted(licenses.items()):
        out.extend(["", f"{title} ({identifier})", "Used by:"])
        for name, version in sorted(used):
            repo = packages[name, version].get("repository")
            out.append(f"  {name} {version}" + (f" ({repo})" if repo else ""))
        out.extend(["", text.rstrip(), LINE])

    out.extend(["", "Further notices and bundled software:"])
    for name, version in sorted(third_party):
        for filename, text in extra_notices(packages[name, version], inputs):
            out.extend(["", f"{name} {version}: {filename}", "", text.rstrip(), LINE])
    return "".join(
        line.rstrip() + "\n" for line in "\n".join(out).splitlines()
    ).encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--check", action="store_true", help="fail if the notices are stale"
    )
    args = parser.parse_args()
    with (HERE / "inputs.toml").open("rb") as f:
        generated = generate(tomllib.load(f))
    if args.check:
        if not NOTICES.exists() or NOTICES.read_bytes() != generated:
            sys.exit(
                f"{NOTICES.name} is stale: run engine-notices/notices.py and commit the result"
            )
        print(f"{NOTICES.name} is up to date")
    else:
        NOTICES.write_bytes(generated)
        print(f"Wrote {NOTICES}")


if __name__ == "__main__":
    main()
