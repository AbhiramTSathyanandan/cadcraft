#!/usr/bin/env python3
"""Static checks of the Craneye CAD Windows packaging and its workflow (stdlib only, text checks).

    python3 -I packaging/windows/craneye_windows_tests.py
"""

import os
import re
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
WORKFLOW = os.path.join(ROOT, ".github", "workflows", "craneye-windows-msi.yml")


def read(path):
    with open(path, encoding="utf-8") as f:
        return f.read()


class CraneyeWindowsPackaging(unittest.TestCase):
    def test_workflow_builds_an_unsigned_dev_msi(self):
        text = read(WORKFLOW)
        # Pushes build dev; only a manual run may pick prod (the input defaults to dev).
        self.assertIn("CRANEYE_STAGE: ${{ github.event_name == 'workflow_dispatch' && inputs.stage || 'dev' }}", text)
        self.assertIn("package.ps1 -Arch x64", text)
        self.assertIn("test-install-policy.ps1", text)
        self.assertIn("wix --version 5.0.2", text)
        self.assertRegex(text, r"actions/upload-artifact@[0-9a-f]{40}")
        self.assertRegex(text, r"actions/checkout@[0-9a-f]{40}")
        self.assertNotIn("secrets.", text)
        self.assertRegex(text, r"(?m)^permissions:\s*\n\s+contents: read\s*$")

    def test_a_manual_run_can_build_prod_without_secrets(self):
        text = read(WORKFLOW)
        dispatch = re.search(r"(?ms)^  workflow_dispatch:\n(.*?)^\S", text)
        self.assertIsNotNone(dispatch, "a manual trigger with inputs")
        body = dispatch.group(1)
        self.assertRegex(body, r"stage:")
        self.assertRegex(body, r"options:\s*\[\s*dev,\s*prod\s*\]")
        self.assertRegex(body, r"default:\s*dev")
        # The artifact says which stage it is, and the values come from the committed manifest.
        self.assertIn("name: craneye-cad-windows-x64-unsigned-${{ env.CRANEYE_STAGE }}", text)
        self.assertNotIn("secrets.", text)

    def test_prod_packages_are_named_prod(self):
        text = read(os.path.join(HERE, "package.ps1"))
        self.assertIn("$StageSuffix = if ($env:CRANEYE_STAGE -eq 'prod') { '-prod' } else { '' }", text)
        self.assertIn('"craneye-cad-$Version-windows-$Arch$StageSuffix.msi"', text)
        self.assertIn('"craneye-cad-$Version-windows-$Arch$StageSuffix-portable.zip"', text)

    def test_workflow_pins_the_toolchain_the_mac_builds_use(self):
        text = read(WORKFLOW)
        self.assertIn("RUST_TOOLCHAIN: 1.99.0", text)
        self.assertIn("rustup toolchain install $env:RUST_TOOLCHAIN", text)
        self.assertNotIn("rustup update stable", text)

    def test_workflow_only_builds_never_publishes(self):
        text = read(WORKFLOW)
        for word in ("release", "publish", "gh-pages", "wrangler", "softprops", "id-token"):
            for line in text.splitlines():
                if line.lstrip().startswith("#"):
                    continue
                self.assertNotIn(word, line.lower(), f"{word!r} in: {line}")

    def test_workflow_runs_on_the_craneye_desktop_branch(self):
        text = read(WORKFLOW)
        push = re.search(r"(?ms)^  push:\n(.*?)^  [a-z_]+:", text)
        self.assertIsNotNone(push, "a push trigger")
        self.assertRegex(push.group(1), r"branches:\s*\[\s*craneye/desktop\s*\]")
        self.assertRegex(text, r"(?m)^  workflow_dispatch:")

    def test_package_script_requires_a_stage_and_names_craneye(self):
        text = read(os.path.join(HERE, "package.ps1"))
        self.assertIn("if (-not $env:CRANEYE_STAGE) { throw 'CRANEYE_STAGE is required: dev or prod (test builds use dev)' }", text)
        self.assertIn('"craneye-cad-$Version-windows-$Arch$StageSuffix.msi"', text)
        self.assertIn('"craneye-cad-$Version-windows-$Arch$StageSuffix-portable.zip"', text)
        self.assertNotIn('"cadcraft-$Version-windows-$Arch.msi"', text)
        # The stage check comes before anything is built.
        self.assertLess(text.index("CRANEYE_STAGE is required"), text.index("cargo build"))


    def test_the_cli_is_not_in_the_installer_or_zip(self):
        # Ruling 3: the CLI is the product without the sign-in, so no Windows package ships it.
        wxs = read(os.path.join(HERE, "cadcraft.wxs"))
        self.assertNotRegex(wxs, r"(?i)cadcraft-cli|CadcraftCli")
        policy = read(os.path.join(HERE, "install-policy.json"))
        self.assertNotIn("cadcraft-cli", policy)
        for line in read(os.path.join(HERE, "package.ps1")).splitlines():
            if line.lstrip().startswith("#"):
                continue
            self.assertNotIn("cadcraft-cli", line, line)
        # The one build makes the app and the launcher, for the same stage.
        self.assertRegex(read(os.path.join(HERE, "package.ps1")), r"cargo build --release --locked -p cadcraft -p craneye-cad-mcp --target")

    def test_the_launcher_ships_in_the_installer_and_the_zip(self):
        ps = read(os.path.join(HERE, "package.ps1"))
        # Both executables are checked: the app is a GUI program, the launcher a console one (an agent
        # talks to it over stdin and stdout).
        self.assertIn("@('cadcraft.exe', 2), @('craneye-cad-mcp.exe', 3)", ps)
        self.assertIn("Copy-Item (Join-Path $Bin 'craneye-cad-mcp.exe') $Stage", ps)
        self.assertIn("sign.ps1') (Join-Path $Stage 'craneye-cad-mcp.exe')", ps)
        # The zip takes every .exe of the staging folder, so the launcher is in it.
        self.assertIn("Copy-Item (Join-Path $Stage '*.exe') $Portable", ps)
        wxs = read(os.path.join(HERE, "cadcraft.wxs"))
        self.assertIn('<File Id="CraneyeLauncherExe" Source="$(var.BinDir)\\craneye-cad-mcp.exe"', wxs)
        policy = read(os.path.join(HERE, "install-policy.json"))
        self.assertRegex(policy, r'"payloads": \[\s*"cadcraft.exe",\s*"craneye-cad-mcp.exe"\s*\]')


    def test_the_portable_zip_names_craneye_cad(self):
        # The notes a tester reads in the portable zip name the product, not the upstream app.
        for line in read(os.path.join(HERE, "package.ps1")).splitlines():
            if "portable.txt" in line and "Set-Content" in line:
                self.assertIn("Craneye CAD portable mode", line)
                self.assertNotIn("'CADCraft portable mode", line)


if __name__ == "__main__":
    unittest.main()
