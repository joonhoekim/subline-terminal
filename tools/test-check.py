#!/usr/bin/env python3
"""Checks which tests tools/test.py picks for a change: python3 tools/test-check.py"""

import importlib.util
import re
import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.dont_write_bytecode = True
spec = importlib.util.spec_from_file_location("picker", ROOT / "tools/test.py")
picker = importlib.util.module_from_spec(spec)
spec.loader.exec_module(picker)


class Picks(unittest.TestCase):
    def test_every_source_file_has_a_rule_of_its_own(self):
        files = subprocess.run(["git", "ls-files", "crates/surface", "crates/core", "crates/daemon", "crates/gateway", "crates/terminal"], cwd=ROOT, check=True, capture_output=True, text=True).stdout.split()
        self.assertTrue(files)
        self.assertEqual([f for f in files if picker.tests_of(f) == picker.ALL], [])

    def test_a_topic_of_the_window_tests_runs_alone(self):
        self.assertEqual(picker.filter_of(["crates/terminal/tests/window/scroll.rs"]), "(binary(window) & test(/^scroll::/))")

    def test_what_the_topics_share_runs_the_whole_binary_and_no_topic_twice(self):
        both = ["crates/terminal/tests/window/rig.rs", "crates/terminal/tests/window/scroll.rs"]
        self.assertEqual(picker.filter_of(both), "binary(window)")

    def test_a_test_of_the_core_runs_no_session_and_no_window(self):
        self.assertEqual(picker.filter_of(["crates/core/src/view/tests/splits.rs"]), picker.CORE)

    def test_surface_changes_include_the_hosts_and_the_new_library(self):
        wanted = picker.filter_of(["crates/surface/src/keys.rs"])
        for tests in (picker.QUICK["subline-terminal-surface"], picker.CORE, picker.TERMINAL, picker.WINDOW):
            self.assertIn(tests, wanted)

    def test_the_daemon_runs_the_tests_of_the_terminal_that_start_it(self):
        wanted = picker.filter_of(["crates/daemon/src/session.rs"])
        for tests in (picker.DAEMON, "binary(sessions)", "binary(cli)", "binary(window)", "binary(serve)"):
            self.assertIn(tests, wanted)

    def test_the_page_runs_its_own_tests_and_the_commands_it_calls_run_them_too(self):
        self.assertEqual(picker.filter_of(["crates/gateway/src/page/app.js"]), f"{picker.QUICK['subline-terminal-gateway']} | binary(serve)")
        self.assertIn("binary(serve)", picker.filter_of(["crates/terminal/src/cli/screen.rs"]))

    def test_the_protocol_the_testkit_and_the_dependencies_run_everything(self):
        for path in ("crates/proto/src/lib.rs", "crates/testkit/src/lib.rs", "Cargo.lock", ".config/nextest.toml", "flake.nix"):
            self.assertEqual(picker.filter_of(["docs/guide.md", path]), "all()", path)

    def test_the_tests_the_documents_name_are_there(self):
        sources = "".join(f.read_text() for f in (ROOT / "crates").rglob("*.rs"))
        for doc in [*ROOT.glob("*.md"), *(ROOT / "docs").rglob("*.md"), *(ROOT / "examples").rglob("*.md")]:
            for name in re.findall(r"`([a-z]+(?:_[a-z0-9]+){4,})`", doc.read_text()):
                self.assertIn(f"fn {name}(", sources, f"{doc.relative_to(ROOT)} names {name}")

    def test_the_documents_run_nothing(self):
        self.assertIsNone(picker.filter_of(["docs/testing.md", "README.md", "site/package.json"]))
        self.assertIsNone(picker.filter_of([]))


if __name__ == "__main__":
    unittest.main()
