#!/usr/bin/env python3
"""Static checks for the hand-written Xcode project (runs on any OS with Python 3).

The Xcode project is written by hand, so before Xcode tries to build it this
script checks that its pieces agree with each other and with the Rust core:

  * Info.plist parses and is landscape-only,
  * project.pbxproj has balanced brackets, every object ID is defined and used,
    and every referenced source/resource file exists,
  * the shared scheme points at the KyuDoom target,
  * kyu_mobile.h declares exactly the functions exported by src/mobile.rs,
  * every kyu_app_* call in Swift is declared in the header,
  * touch button key codes match the KYU_KEY_* defines,
  * build_rust.sh knows all three Rust iOS targets.

Usage: python3 ios/check_project.py
"""

from __future__ import annotations

import plistlib
import re
import sys
import xml.etree.ElementTree as ET
from pathlib import Path

IOS = Path(__file__).resolve().parent
ROOT = IOS.parent
APP = IOS / "KyuDoom"
PBXPROJ = IOS / "KyuDoom.xcodeproj" / "project.pbxproj"
SCHEME = IOS / "KyuDoom.xcodeproj" / "xcshareddata" / "xcschemes" / "KyuDoom.xcscheme"
HEADER = APP / "kyu_mobile.h"
BRIDGING = APP / "KyuDoom-Bridging-Header.h"
MOBILE_RS = ROOT / "src" / "mobile.rs"
BUILD_SH = IOS / "build_rust.sh"

errors: list[str] = []


def check(condition: bool, message: str) -> None:
    if not condition:
        errors.append(message)


def read(path: Path) -> str:
    try:
        return path.read_text(encoding="utf-8")
    except OSError as error:
        errors.append(f"cannot read {path}: {error}")
        return ""


def strip_c_comments(text: str) -> str:
    return re.sub(r"/\*.*?\*/", "", text, flags=re.S)


def check_info_plist() -> None:
    text = read(APP / "Info.plist")
    if not text:
        return
    try:
        info = plistlib.loads(text.encode("utf-8"))
    except Exception as error:  # plistlib raises several exception types
        errors.append(f"Info.plist does not parse: {error}")
        return

    landscape = {
        "UIInterfaceOrientationLandscapeLeft",
        "UIInterfaceOrientationLandscapeRight",
    }
    for key in (
        "UISupportedInterfaceOrientations",
        "UISupportedInterfaceOrientations~ipad",
    ):
        orientations = info.get(key, [])
        check(
            set(orientations) == landscape,
            f"Info.plist: {key} must contain exactly {sorted(landscape)}, got {orientations}",
        )
    check(info.get("UIStatusBarHidden") is True, "Info.plist: UIStatusBarHidden must be true")
    check("UILaunchScreen" in info, "Info.plist: UILaunchScreen is missing")
    for key in (
        "CFBundleExecutable",
        "CFBundleIdentifier",
        "CFBundleName",
        "CFBundlePackageType",
        "CFBundleShortVersionString",
        "CFBundleVersion",
    ):
        check(bool(info.get(key)), f"Info.plist: {key} is missing")
    print(f"Info.plist: ok ({len(info)} keys, landscape only)")


def check_project_file() -> None:
    text = read(PBXPROJ)
    if not text:
        return

    for open_char, close_char in (("{", "}"), ("(", ")")):
        check(
            text.count(open_char) == text.count(close_char),
            f"project.pbxproj: unbalanced '{open_char}' / '{close_char}'",
        )

    defined = set(re.findall(r"^\t\t([0-9A-F]{24}) ", text, flags=re.M))
    used = set(re.findall(r"\b[0-9A-F]{24}\b", text))
    undefined = sorted(used - defined)
    check(not undefined, f"project.pbxproj: undefined object IDs: {undefined}")

    for object_id in defined:
        references = len(re.findall(rf"\b{object_id}\b", text))
        check(references >= 2, f"project.pbxproj: {object_id} is never referenced")

    for name in (
        "AppDelegate.swift",
        "GameViewController.swift",
        "KyuEngine.swift",
        "TouchControlsView.swift",
    ):
        check((APP / name).is_file(), f"missing Swift source ios/KyuDoom/{name}")
        check(f"{name} in Sources" in text, f"project.pbxproj: {name} is not in Sources")

    for name in ("Info.plist", "KyuDoom-Bridging-Header.h", "kyu_mobile.h"):
        check((APP / name).is_file(), f"missing ios/KyuDoom/{name}")
        check(name in text, f"project.pbxproj: {name} is not referenced")

    doom_resource = (IOS / "KyuDoom" / "../../examples/doom.kyu").resolve()
    check(doom_resource.is_file(), "examples/doom.kyu is missing")
    check(
        "path = ../../examples/doom.kyu" in text,
        "project.pbxproj: doom.kyu must be referenced as ../../examples/doom.kyu",
    )

    for marker in (
        "ENABLE_USER_SCRIPT_SANDBOXING = NO",
        "alwaysOutOfDate = 1",
        "build_rust.sh",
        "-L$(SRCROOT)/Libs/$(PLATFORM_NAME)",
        "-lkyulang",
        "INFOPLIST_FILE = KyuDoom/Info.plist",
        'SWIFT_OBJC_BRIDGING_HEADER = "KyuDoom/KyuDoom-Bridging-Header.h"',
        "IPHONEOS_DEPLOYMENT_TARGET = 15.0",
    ):
        check(marker in text, f"project.pbxproj: missing '{marker}'")

    bridging = read(BRIDGING)
    if bridging:
        check(
            '#include "kyu_mobile.h"' in bridging,
            'bridging header must #include "kyu_mobile.h"',
        )

    print(f"project.pbxproj: ok ({len(defined)} objects, all referenced, all files present)")


def check_scheme() -> None:
    scheme_text = read(SCHEME)
    if not scheme_text:
        return
    try:
        root = ET.fromstring(scheme_text)
    except ET.ParseError as error:
        errors.append(f"KyuDoom.xcscheme is not valid XML: {error}")
        return

    text = read(PBXPROJ)
    target = re.search(
        r"([0-9A-F]{24}) /\* KyuDoom \*/ = \{\s*isa = PBXNativeTarget;", text
    )
    check(target is not None, "project.pbxproj: PBXNativeTarget KyuDoom not found")
    references = root.findall(".//BuildableReference")
    check(bool(references), "KyuDoom.xcscheme: no BuildableReference")
    for reference in references:
        check(
            target is not None
            and reference.get("BlueprintIdentifier") == target.group(1),
            "KyuDoom.xcscheme: BlueprintIdentifier does not match the KyuDoom target",
        )
        check(
            reference.get("BlueprintName") == "KyuDoom"
            and reference.get("BuildableName") == "KyuDoom.app",
            "KyuDoom.xcscheme: unexpected BlueprintName / BuildableName",
        )
    check(root.find("LaunchAction") is not None, "KyuDoom.xcscheme: LaunchAction is missing")
    print("KyuDoom.xcscheme: ok (points at the KyuDoom target)")


def check_c_abi() -> None:
    header = strip_c_comments(read(HEADER))
    rust = read(MOBILE_RS)
    if not header or not rust:
        return

    header_fns = set(re.findall(r"\b(kyu_app_[a-z0-9_]+)\s*\(", header))
    rust_fns = set(re.findall(r'extern\s+"C"\s+fn\s+(kyu_app_[a-z0-9_]+)\s*\(', rust))
    no_mangle = len(re.findall(r"#\[unsafe\(no_mangle\)\]", rust))

    check(
        header_fns == rust_fns,
        "C ABI mismatch: header only "
        f"{sorted(header_fns - rust_fns)}, Rust only {sorted(rust_fns - header_fns)}",
    )
    check(
        len(rust_fns) == no_mangle,
        "src/mobile.rs: no_mangle count does not match extern functions",
    )

    for swift in sorted(APP.glob("*.swift")):
        calls = set(re.findall(r"\b(kyu_app_[a-z0-9_]+)\s*\(", read(swift)))
        unknown = calls - header_fns
        check(not unknown, f"{swift.name}: calls not declared in kyu_mobile.h: {sorted(unknown)}")

    header_keys = {
        name: int(value)
        for name, value in re.findall(r"#define\s+KYU_KEY_([A-Z0-9_]+)\s+(\d+)", header)
    }
    touch = strip_c_comments(read(APP / "TouchControlsView.swift"))
    swift_keys = {
        name: int(value)
        for name, value in re.findall(
            r"static\s+let\s+(\w+)\s*:\s*Int32\s*=\s*(\d+)", touch
        )
    }
    aliases = {"one": "1", "two": "2"}
    for name, value in swift_keys.items():
        key_name = aliases.get(name, name.upper())
        check(
            header_keys.get(key_name) == value,
            f"TouchControlsView.swift: KyuKey.{name} = {value} does not match "
            f"KYU_KEY_{key_name} ({header_keys.get(key_name)})",
        )

    print(
        f"C ABI: ok ({len(header_fns)} functions, "
        f"{len(swift_keys)} touch key codes match kyu_mobile.h)"
    )


def check_build_script() -> None:
    script = read(BUILD_SH)
    if not script:
        return
    for marker in (
        "aarch64-apple-ios",
        "aarch64-apple-ios-sim",
        "x86_64-apple-ios",
        "--no-default-features --features mobile",
        "lipo",
        "ios/Libs/$PLATFORM",
    ):
        check(marker in script, f"ios/build_rust.sh: missing '{marker}'")
    print("build_rust.sh: ok (device + universal simulator targets)")


def main() -> int:
    check_info_plist()
    check_project_file()
    check_scheme()
    check_c_abi()
    check_build_script()
    if errors:
        print("\nios project wiring errors:", file=sys.stderr)
        for error in errors:
            print(f"  - {error}", file=sys.stderr)
        return 1
    print("ios project wiring OK")
    return 0


if __name__ == "__main__":
    sys.exit(main())
