"""Sign a release of neosian, after checking that GitHub built it from our commit.

neosian installs a new version only when the list of its files is signed with one of
two keys. The first lies in the security chip of its maintainer's Mac and asks for a
finger each time. The second lies offline, for the day the Mac is gone.

    uv run --no-project python scripts/release/sign.py keys DIRECTORY
    uv run --no-project python scripts/release/sign.py sign 3.15.0 [--spare FILE]

`keys` makes both, once, and prints the public halves for `update/signed.rs`. DIRECTORY
is where the second one goes, such as a USB stick. It is locked with a password that the
script makes and puts in the clipboard, for the password manager; it shows it nowhere.
`sign` takes the release from GitHub, asks GitHub's own record for each file whether it
was built from the commit that the tag has here, signs the list and uploads it. What
is new, as the changelog's headings say it, goes along: `neosian update` shows it.
"""

import argparse
import base64
import datetime
import hashlib
import json
import os
import re
import secrets
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REPOSITORY = "mausa-ai/neosian"
FOLDER = Path.home() / ".neosian-release"
KEY = FOLDER / "mac.key"
LABEL = b"neosian release 1\n"
NAME = "neosian-signed.json"
SIGNED = ("neosian-installer.sh", "neosian-installer.ps1")
ARCHIVES = (".tar.xz", ".zip")
PREFIX = "neosian-"
# As many as `neosian update` shows, and as long as one line of a sentence may be.
NEWS, NEWS_LETTERS = 6, 120


def run(*command: str, given: bytes | None = None, password: str = "") -> bytes:
    # A password goes along where other programs of this Mac cannot read it.
    env = {**os.environ, "PASSWORD": password} if password else None
    return subprocess.run(
        command, input=given, stdout=subprocess.PIPE, cwd=ROOT, env=env, check=True
    ).stdout


def tool() -> str:
    """The small program that talks to the security chip, made here from its source."""
    source = Path(__file__).with_name("key.swift")
    FOLDER.mkdir(mode=0o700, exist_ok=True)
    made = FOLDER / f"key-{hashlib.sha256(source.read_bytes()).hexdigest()[:16]}"
    if not made.exists():
        run("swiftc", "-O", str(source), "-o", str(made))
    return str(made)


def spare(directory: Path) -> str:
    """Makes the second key. Only a file with a password on it ever touches a disk."""
    path = directory / "neosian release key.pem"
    if path.exists():
        sys.exit(f"{path} is there already")
    curve = ("genpkey", "-algorithm", "EC", "-pkeyopt", "ec_paramgen_curve:P-256")
    secret = run("openssl", *curve)
    password = secrets.token_urlsafe(32)
    locked = ("pkcs8", "-topk8", "-v2", "aes-256-cbc", "-passout", "env:PASSWORD")
    path.touch(mode=0o600)
    try:
        run("openssl", *locked, "-out", str(path), given=secret, password=password)
        run("pbcopy", given=password.encode())
    except BaseException:
        path.unlink()  # half a key would stand in the way of the next try
        raise
    shown = run("openssl", "pkey", "-pubout", "-outform", "DER", given=secret)
    return base64.b64encode(shown[-65:]).decode()


def keys(directory: Path) -> None:
    if not directory.is_dir():
        sys.exit(f"{directory} is not a folder")
    if KEY.exists():
        first = run(tool(), "public", str(KEY)).decode().strip()
    else:
        first = run(tool(), "create", str(KEY)).decode().strip()
    second = spare(directory)
    print(
        "The second key is in the folder. Its password is in the clipboard: paste it into"
        " your password manager now, and keep both apart."
    )
    print(
        f"\nThe public halves, for crates/neosian/src/update/signed.rs:\n{first}\n{second}"
    )


def pinned() -> list[str]:
    text = (ROOT / "crates/neosian/src/update/signed.rs").read_text()
    return re.findall(r'^    "([A-Za-z0-9+/=]{88})",$', text, re.M)


def news(version: str, changelog: str) -> list[str]:
    """The sentence in bold that each entry of this version begins with."""
    _, found, rest = changelog.partition(f"\n## [{version}]")
    if not found:
        sys.exit(f"docs/CHANGELOG.md has no {version}")
    entries = re.findall(r"^- \*\*(.+?)\*\*", rest.split("\n## [")[0], re.M | re.S)
    said = [" ".join(entry.replace("`", "").split()) for entry in entries]
    return [one for one in said if len(one) <= NEWS_LETTERS][:NEWS]


def sign(version: str, spare_key: Path | None) -> None:
    tag = f"v{version}"
    commit = run("git", "rev-parse", f"{tag}^{{commit}}").decode().strip()
    new = news(version, run("git", "show", f"{tag}:docs/CHANGELOG.md").decode())
    with tempfile.TemporaryDirectory(prefix="neosian-sign-") as directory:
        work = Path(directory)
        ask = (
            "gh",
            "release",
            "download",
            tag,
            "--repo",
            REPOSITORY,
            "--dir",
            str(work),
        )
        patterns = [f"--pattern={PREFIX}*{end}" for end in (*ARCHIVES, ".sh", ".ps1")]
        run(*ask, *patterns)
        files = sorted(path for path in work.iterdir())
        for path in files:
            # GitHub's record names the commit and the workflow that made the file.
            run(
                *("gh", "attestation", "verify", str(path), "--repo", REPOSITORY),
                *("--source-digest", commit, "--source-ref", f"refs/tags/{tag}"),
                *("--signer-workflow", f"{REPOSITORY}/.github/workflows/release.yml"),
            )
            print(f"built by GitHub from {commit[:12]}: {path.name}")
        missing = [name for name in SIGNED if not (work / name).exists()]
        if missing or len(files) != len(SIGNED) + 5:
            sys.exit(f"unexpected files: {[path.name for path in files]}")
        said = json.dumps(
            {
                "version": version,
                "commit": commit,
                "at": datetime.datetime.now(datetime.UTC).strftime(
                    "%Y-%m-%dT%H:%M:%SZ"
                ),
                "files": {
                    path.name: hashlib.sha256(path.read_bytes()).hexdigest()
                    for path in files
                },
                "new": new,
            }
        )
        given = LABEL + said.encode()
        if spare_key:
            made = run(
                "openssl", "dgst", "-sha256", "-sign", str(spare_key), given=given
            )
        else:
            reason = f"sign neosian {version}"
            made = base64.b64decode(run(tool(), "sign", str(KEY), reason, given=given))
        signature = base64.b64encode(made).decode()
        check(given, made, work)
        signed = work / NAME
        signed.write_text(json.dumps({"release": said, "signature": signature}) + "\n")
        run("gh", "release", "upload", tag, str(signed), "--repo", REPOSITORY)
    print(f"neosian {version} is signed: computers may install it now.")


def check(said: bytes, signature: bytes, work: Path) -> None:
    """One of the two keys that neosian knows must have made it."""
    head = bytes.fromhex("3059301306072a8648ce3d020106082a8648ce3d030107034200")
    given = work / "signature"
    given.write_bytes(signature)
    for number, key in enumerate(pinned()):
        path = work / f"{number}.der"
        path.write_bytes(head + base64.b64decode(key))
        command = (
            "openssl",
            "dgst",
            "-sha256",
            "-keyform",
            "DER",
            "-verify",
            str(path),
        )
        done = subprocess.run(
            (*command, "-signature", str(given)),
            input=said,
            capture_output=True,
            check=False,
        )
        if done.returncode == 0:
            return
    sys.exit("this key is not one of the two in update/signed.rs; nothing was uploaded")


def place(given: str) -> Path:
    """What was meant where the person stands, since the programs start in the repository."""
    return Path(given).expanduser().resolve()


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("keys").add_argument("directory", type=place)
    signing = commands.add_parser("sign")
    signing.add_argument("version")
    signing.add_argument("--spare", type=place)
    args = parser.parse_args()
    for program in ("gh", "git", "openssl", "swiftc"):
        if not shutil.which(program):
            sys.exit(f"{program} is needed")
    if args.command == "keys":
        keys(args.directory)
    else:
        sign(args.version, args.spare)


if __name__ == "__main__":
    main()
