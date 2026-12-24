#!/usr/bin/env python3
"""Adds the data to a program, so that one file holds the whole game.

usage: package.py PROGRAM DATA OUTPUT

DATA is a .tar.zst from a data release.  The entries are stored without
compression, since the game reads them in place, and since the files in the
packs are compressed already.  With - as PROGRAM, OUTPUT is only the archive.
"""

import shutil
import subprocess
import sys
import tarfile
import zipfile

program, data, output = sys.argv[1:]
if program == "-":
    open(output, "wb").close()
else:
    shutil.copy(program, output)

unpack = subprocess.Popen(["zstd", "-dcq", data], stdout=subprocess.PIPE)
# Mode "a" puts the archive behind a program.
with (
    tarfile.open(fileobj=unpack.stdout, mode="r|") as tar,
    zipfile.ZipFile(output, "a", zipfile.ZIP_STORED) as archive,
):
    for entry in tar:
        if entry.isfile():
            info = zipfile.ZipInfo(entry.name.removeprefix("./"), (1980, 1, 1, 0, 0, 0))
            info.external_attr = 0o644 << 16
            info.file_size = entry.size
            with archive.open(info, "w") as out:
                shutil.copyfileobj(tar.extractfile(entry), out, 1 << 20)
if unpack.wait():
    sys.exit(f"cannot unpack {data}")
