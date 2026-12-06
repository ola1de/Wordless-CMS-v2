#!/usr/bin/env python3
"""Fetch the Azuranook theme's self-hosted binary assets.

The replica theme's fonts and header logo are embedded by
crates/wordless-themes/src/registry.rs via include_bytes!, but the
binary files are NOT committed (the snapshot push handles text only),
so a fresh clone / CI runner has no asset files until they are
fetched. This script downloads them once from their original URLs
(the same URLs recorded in crates/wordless-blogger/src/selfhost.rs)
and verifies every file's SHA256, so the bytes are exactly the ones
the replica work verified locally. Pure stdlib, deterministic.

Usage: python3 scripts/fetch-azuranook-assets.py
Exit code is non-zero if any download fails or any hash mismatches.
"""

import hashlib
import os
import sys
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
THEME_DIR = os.path.join(ROOT, "themes", "azuranook")

# (source URL, path relative to themes/azuranook, expected SHA256)
ASSETS = [
    (
        "https://fonts.gstatic.com/s/montserrat/v14/JTUSjIg1_i6t8kCHKm459Wlhyw.woff2",
        "assets/fonts/montserrat-latin-400.woff2",
        "8767f01caa430c5bd4e3b008a8e9dfe022156a4e91a23c394fdcb05c267f1b94",
    ),
    (
        "https://fonts.gstatic.com/s/montserrat/v14/JTURjIg1_i6t8kCHKm45_bZF3gnD_g.woff2",
        "assets/fonts/montserrat-latin-600.woff2",
        "d10e701c44ab739c7d711b6483def0c6cd47e5a3d04eda1df2c5cbb08f21d81a",
    ),
    (
        "https://fonts.gstatic.com/s/montserrat/v14/JTURjIg1_i6t8kCHKm45_dJE3gnD_g.woff2",
        "assets/fonts/montserrat-latin-700.woff2",
        "4545eb1dec25fe868d19dc292d417d8a9e41c0276d75a4eaf524a9db21aa705a",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWKBXyIfDnIV7nBrXw.woff2",
        "assets/fonts/rubik-latin-400.woff2",
        "dc3dd1958c8c96494a868ce922090704dfe779f54e7b059408077b6d59584d13",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWHBXyIfDnIV7Eyjmmd8WA.woff2",
        "assets/fonts/rubik-latin-500.woff2",
        "c04a44e086dd1f503e6d2ab7a5c1a935b06e131c95287760aa104b9530abe430",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWEBXyIfDnIV7nEnX661A.woff2",
        "assets/fonts/rubik-italic-latin-400.woff2",
        "ad60c029de17fd9ac8174a79d9ed0876cb4756dfe24bc120cdabf9d4046c212a",
    ),
    (
        "https://fonts.gstatic.com/s/rubik/v9/iJWBBXyIfDnIV7nElY2ZwWL-6Q.woff2",
        "assets/fonts/rubik-italic-latin-500.woff2",
        "f02beb31f8e98b643909df4d8e7402de6a718f6e5f7d985ee1e750c6fb58ed8b",
    ),
    (
        "https://blogger.googleusercontent.com/img/a/AVvXsEgaIyjvVs1pxsDIR7Eo0f__pypBFrBND8a1WJBGJ0G5sL0p6HKLOoqymvw70_TueNIsA5oqUtW37sf-Y-JxFTV1o9NzoZcSUOzBjY7HOqruchq5q57brhPLOLptSouuyaEBhBX44lukuHyPNKcJpnOW-oFPm6u8x62iyJpSBWBv-3JPZk_dorDGX3dN1a8=s550",
        "assets/images/azura-nook-header.png",
        # Hash updated 2026-12-06: Blogger re-encoded the file upstream
        # (CI run #25 failed on this). The new bytes are verified the
        # SAME image: 550x98 PNG, pixel-identical to the old file
        # (0 differing pixels, RMSE 0.0) — only the embedded EXIF
        # profile in the zTXt chunk changed (34 -> 200 bytes). Do NOT
        # "fix" this by deleting the check; update the hash only after
        # re-verifying the pixels like this.
        "04f1d1dade3417f9e93d6694a1c2bdff189fa0d02ee9f404892712e8bad8bb5e",
    ),
]


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(65536), b""):
            h.update(chunk)
    return h.hexdigest()


def main():
    failed = False
    for url, rel, expected in ASSETS:
        dest = os.path.join(THEME_DIR, rel)
        if os.path.exists(dest) and sha256_file(dest) == expected:
            print("ok %s (%d bytes, already present)" % (dest, os.path.getsize(dest)))
            continue
        os.makedirs(os.path.dirname(dest), exist_ok=True)
        tmp = dest + ".tmp"
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "Mozilla/5.0"})
            with urllib.request.urlopen(req, timeout=60) as resp, open(tmp, "wb") as out:
                out.write(resp.read())
        except Exception as e:
            print("failed to download %s: %s" % (url, e), file=sys.stderr)
            failed = True
            continue
        got = sha256_file(tmp)
        if got != expected:
            print(
                "hash mismatch for %s: got %s, expected %s" % (dest, got, expected),
                file=sys.stderr,
            )
            os.remove(tmp)
            failed = True
            continue
        os.replace(tmp, dest)
        print("wrote %s (%d bytes)" % (dest, os.path.getsize(dest)))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
