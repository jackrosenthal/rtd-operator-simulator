#!/usr/bin/env python3
"""Writes a folder which stands in for Apple's SDK when linking.

usage: sdk.py FOLDER

The license of Apple's SDK ties its use to Apple's hardware.  The stubs only
name the libraries which the program loads.  With `-undefined dynamic_lookup`,
macOS finds each symbol among the loaded libraries when the program starts.
"""

import pathlib
import sys

# With the version in the path of the library.
FRAMEWORKS = {
    "AppKit": "C",
    "ApplicationServices": "A",
    "AudioToolbox": "A",
    "Carbon": "A",
    "CoreAudio": "A",
    "CoreFoundation": "A",
    "CoreGraphics": "A",
    "CoreVideo": "A",
    "Foundation": "C",
    "IOKit": "A",
    "Metal": "A",
    "QuartzCore": "A",
}

STUB = """\
--- !tapi-tbd
tbd-version:     4
targets:         [ x86_64-macos, arm64-macos ]
install-name:    '{}'
...
"""

root = pathlib.Path(sys.argv[1])
libraries = {"usr/lib/libobjc.tbd": "/usr/lib/libobjc.A.dylib"}
for name, version in FRAMEWORKS.items():
    folder = f"System/Library/Frameworks/{name}.framework"
    libraries[f"{folder}/{name}.tbd"] = f"/{folder}/Versions/{version}/{name}"
for path, install_name in libraries.items():
    (root / path).parent.mkdir(parents=True, exist_ok=True)
    (root / path).write_text(STUB.format(install_name))
