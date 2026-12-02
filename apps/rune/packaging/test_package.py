import json
from pathlib import Path
import struct
import tempfile
import unittest

from package import DESKTOP, TARGETS, icon_entries, target_machine
from source import ENGINE_REVISION_FILE, SOURCE_INVENTORY, command, digest, inventory, web_rebuild


class PackageTests(unittest.TestCase):
    def test_detects_macos_architecture(self):
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "VibeShape"
            for target, cpu in (("aarch64-apple-darwin", 0x0100000C), ("x86_64-apple-darwin", 0x01000007)):
                file.write_bytes(struct.pack("<II", 0xFEEDFACF, cpu))
                target_machine(file, target)
                other = next(key for key in TARGETS if key != target and key.endswith("-darwin"))
                with self.assertRaises(ValueError):
                    target_machine(file, other)

    def test_detects_windows_architecture(self):
        with tempfile.TemporaryDirectory() as directory:
            file = Path(directory) / "VibeShape.exe"
            header = bytearray(64)
            header[:2] = b"MZ"
            struct.pack_into("<I", header, 60, len(header))
            file.write_bytes(header + b"PE\0\0\x64\x86")
            target_machine(file, "x86_64-pc-windows-msvc")
            file.write_bytes(header + b"PE\0\0\x64\xaa")
            with self.assertRaises(ValueError):
                target_machine(file, "x86_64-pc-windows-msvc")

    def test_prepared_icon_has_a_valid_resource_table(self):
        icon = (DESKTOP / "app-icon.ico").read_bytes()
        group, images = icon_entries(icon)
        self.assertEqual(len(group), 6 + 14 * len(images))
        self.assertGreaterEqual(len(images), 1)
        for index, image in enumerate(images):
            entry = 6 + 14 * index
            length, resource_id = struct.unpack_from("<IH", group, entry + 8)
            self.assertEqual((length, resource_id), (len(image), index + 1))
        with self.assertRaises(ValueError):
            icon_entries(icon[:-1])

    def test_source_inventory_contains_native_inputs(self):
        inputs = inventory()
        self.assertTrue({
            "LICENSE",
            "apps/rune/Cargo.lock",
            "apps/rune/automation/Cargo.toml",
            "apps/rune/workbench/patches/component-library.patch",
            "apps/web/public/brand/app-icon.png",
            "apps/desktop/packaging/app-icon.ico",
            "packages/domain/src/part-appearance-presets.json",
        } <= inputs.keys())
        self.assertFalse(any(path.startswith("apps/rune/target/") for path in inputs))

    def test_web_source_inventory_adds_browser_build_inputs(self):
        native = inventory()
        web = inventory(web=True)
        self.assertTrue(native.keys() <= web.keys())
        self.assertIn("apps/rune/build-web.sh", web.keys() - native.keys())
        self.assertIn("apps/rune/web/cad-worker.js", web.keys() - native.keys())
        self.assertIn(".github/workflows/rune-web-package.yml", web.keys() - native.keys())
        self.assertFalse(any(path.startswith("apps/rune/target/") for path in web))

    def test_extracted_inventory_rejects_modified_and_missing_sources(self):
        with tempfile.TemporaryDirectory() as directory:
            parent = Path(directory)
            root = parent / "VibeShape-source"
            revision = root / ENGINE_REVISION_FILE
            revision.parent.mkdir(parents=True)
            revision.write_text("a" * 40, encoding="utf-8")
            script = root / "apps/rune/build-web.sh"
            script.write_text("release", encoding="utf-8")
            origin = {"base_commit": "b" * 40, "solidcraft_revision": "a" * 40,
                      "files": {ENGINE_REVISION_FILE: digest(revision),
                                "apps/rune/build-web.sh": digest(script)}}
            manifest = root / SOURCE_INVENTORY
            manifest.write_text(json.dumps(origin), encoding="utf-8")
            self.assertEqual(inventory(root, web=True), origin["files"])
            self.assertEqual(inventory(root), {ENGINE_REVISION_FILE: digest(revision)})
            command("git", "init", "--quiet", cwd=parent)
            self.assertEqual(inventory(root, web=True), origin["files"])
            script.write_text("modified", encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Extracted source differs"):
                inventory(root, web=True)
            script.unlink()
            with self.assertRaisesRegex(ValueError, "Extracted source differs"):
                inventory(root, web=True)

    def test_rebuild_instructions_use_release_output(self):
        instructions = web_rebuild("1.99.0", "wasm32-unknown-unknown")
        self.assertIn("`apps/rune/target/web-release/`", instructions)


if __name__ == "__main__":
    unittest.main()
