#!/usr/bin/env python3
"""Static checks of the Craneye CAD macOS packaging (stdlib only).

    python3 -I packaging/macos/craneye_package_tests.py
"""

import os
import plistlib
import re
import subprocess
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))


def read(*parts, mode="r"):
    with open(os.path.join(HERE, *parts), mode) as f:
        return f.read()


def code_lines(text):
    """Lines of a shell script that are not comments."""
    return [line for line in text.splitlines() if not line.lstrip().startswith("#")]


class CraneyePackaging(unittest.TestCase):
    def test_bundle_and_volume_are_named_craneye_cad(self):
        script = read("package.sh")
        self.assertIn('APP="$WORK/Craneye CAD.app"', script)
        self.assertIn('-hfs-volume-name "Craneye CAD"', script)
        self.assertIn("craneye-cad-$VERSION-macos-", script)
        for line in code_lines(script):
            self.assertNotIn("CADCraft.app", line)
            self.assertNotIn('-hfs-volume-name "CADCraft"', line)

    def test_a_prod_dmg_is_named_prod(self):
        script = read("package.sh")
        self.assertIn('STAGE_SUFFIX=""; [[ "$CRANEYE_STAGE" = prod ]] && STAGE_SUFFIX="-prod"', script)
        self.assertIn('DMG="$DIST/craneye-cad-$VERSION-macos-$ARCH$STAGE_SUFFIX.dmg"', script)

    def test_the_cli_is_not_shipped(self):
        # A packaged CLI would be the same product without the sign-in, so it is not built or zipped.
        for line in code_lines(read("package.sh")):
            self.assertNotIn("cadcraft-cli", line)

    def test_info_plist_names_the_executable_and_icon(self):
        text = read("Info.plist.in")
        for token in ("@VERSION@", "@SHORT_VERSION@", "@BUILD_SHA@"):
            text = text.replace(token, "1.0.0")
        plist = plistlib.loads(text.encode())
        self.assertEqual(plist["CFBundleExecutable"], "Craneye CAD")
        self.assertEqual(plist["CFBundleIconFile"], "Craneye CAD")
        self.assertEqual(plist["CFBundleIdentifier"], "com.craneye.cad")
        ours = {t["UTTypeIdentifier"] for t in plist["UTImportedTypeDeclarations"]}
        self.assertEqual(ours, {"com.craneye.cad.dxf", "com.craneye.cad.dwg"})
        for doc in plist["CFBundleDocumentTypes"]:
            self.assertEqual(doc["CFBundleTypeIconFile"], "Craneye CAD")

    def test_dmg_layout_names_the_craneye_app(self):
        layout = read("dmg", "dmg-layout.DS_Store", mode="rb")
        self.assertIn("Craneye CAD.app".encode("utf-16-be"), layout)
        self.assertIn("Craneye CAD".encode("utf-16-be"), layout)
        self.assertNotIn("CADCraft".encode("utf-16-be"), layout)
        self.assertRegex(read("dmg", "generate.py"), r'(?m)^VOLUME = "Craneye CAD"(\s|$)')

    def test_background_has_no_upstream_colour(self):
        svg = read("dmg", "background.svg")
        self.assertIn("#0d5065", svg.lower())
        self.assertNotIn("#14a3c7", svg.lower())
        self.assertNotIn("CADCraft", svg)

    def test_package_script_requires_a_stage(self):
        run = subprocess.run(
            ["/bin/bash", os.path.join(HERE, "package.sh"), "--help"],
            env={"PATH": "/usr/bin:/bin"},
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertNotEqual(run.returncode, 0)
        self.assertIn("CRANEYE_STAGE", run.stderr)
        self.assertTrue(re.search(r"dev or prod", run.stderr), run.stderr)


if __name__ == "__main__":
    unittest.main()
