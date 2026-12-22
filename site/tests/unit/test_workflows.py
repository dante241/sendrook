"""Acceptance of the website workflow, the ci.yml path filter and the Pages CNAME.

`.github/workflows/site.yml` and `ci.yml` are read with PyYAML (black-box: only the parsed
documents and files on disk). The built `dist/CNAME` is checked only when a dist exists
(`SITE_DIST` env var, else `site/dist`).

Run: python3 -m unittest discover -s site/tests/unit -p test_workflows.py -v
"""

import os
import re
import subprocess
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[3]
WORKFLOWS = ROOT / ".github" / "workflows"
SITE_WORKFLOW = WORKFLOWS / "site.yml"
CI_WORKFLOW = WORKFLOWS / "ci.yml"
CNAME = ROOT / "site" / "public" / "CNAME"
SITE_PATHS = ["site/**", ".github/workflows/site.yml"]
DOMAIN = "sendrook.dev"
NOT_PR = "github.event_name != 'pull_request'"


def load(path):
    return yaml.safe_load(path.read_text(encoding="utf-8"))


def triggers(doc):
    # PyYAML (YAML 1.1) reads the bare key `on` as the boolean True.
    return doc.get("on", doc.get(True))


def needs(job):
    value = job.get("needs", [])
    return [value] if isinstance(value, str) else list(value)


def uses_steps(job, action):
    return [s for s in job.get("steps", []) if s.get("uses") == action]


def cname_ok(text):
    return text in (DOMAIN, DOMAIN + "\n")


class SiteWorkflowTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.doc = load(SITE_WORKFLOW)
        cls.on = triggers(cls.doc)
        cls.jobs = cls.doc["jobs"]

    def test_ac14_a_triggers_push_master_pr_and_dispatch_on_site_paths(self):
        self.assertEqual(self.on["push"]["branches"], ["master"])
        self.assertEqual(self.on["push"]["paths"], SITE_PATHS)
        self.assertEqual(self.on["pull_request"]["paths"], SITE_PATHS)
        self.assertIn("workflow_dispatch", self.on)

    def test_ac14_b_workflow_permissions_are_contents_read_only(self):
        self.assertEqual(self.doc["permissions"], {"contents": "read"})

    def test_ac14_c_check_job_runs_every_gate_in_order_on_every_trigger(self):
        check = self.jobs["check"]
        self.assertNotIn("if", check)
        text = "\n".join(s["run"] for s in check["steps"] if "run" in s)
        expected = [
            "pnpm -C site install --frozen-lockfile",
            "pnpm -C site check",
            "pnpm -C site build",
            "pnpm -C site check:dist",
            "pnpm -C site check:layout",
        ]
        start = 0
        for command in expected:
            # A command ends where the script name ends: `check` must not match `check:dist`.
            found = re.compile(re.escape(command) + r"(?![\w:-])").search(text, start)
            self.assertIsNotNone(found, f"`{command}` missing or out of order in check")
            start = found.end()

    def test_ac14_d_build_job_uses_astro_action_and_skips_pull_requests(self):
        build = self.jobs["build"]
        self.assertIn("check", needs(build))
        self.assertEqual(build.get("if"), NOT_PR)
        steps = uses_steps(build, "withastro/action@v6")
        self.assertEqual(len(steps), 1)
        self.assertEqual(steps[0].get("with", {}).get("path"), "site")

    def test_ac14_e_deploy_job_publishes_pages_with_job_level_concurrency(self):
        deploy = self.jobs["deploy"]
        self.assertIn("build", needs(deploy))
        self.assertEqual(deploy.get("if"), NOT_PR)
        self.assertEqual(deploy["environment"]["name"], "github-pages")
        perms = deploy["permissions"]
        self.assertEqual(perms.get("pages"), "write")
        self.assertEqual(perms.get("id-token"), "write")
        self.assertEqual(
            deploy["concurrency"], {"group": "pages", "cancel-in-progress": False}
        )
        self.assertEqual(len(uses_steps(deploy, "actions/deploy-pages@v5")), 1)
        self.assertNotIn("concurrency", self.doc)

    def test_ac14_e_check_job_cannot_write_pages(self):
        perms = self.jobs["check"].get("permissions") or {}
        self.assertNotEqual(perms.get("pages"), "write")


class CiWorkflowTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.doc = load(CI_WORKFLOW)
        cls.on = triggers(cls.doc)

    def test_ac14_f_ci_ignores_site_paths_on_push_and_pull_request(self):
        self.assertEqual(self.on["push"]["paths-ignore"], SITE_PATHS)
        self.assertEqual(self.on["pull_request"]["paths-ignore"], SITE_PATHS)
        self.assertEqual(self.on["push"]["branches"], ["master", "main"])

    def test_ac14_f_ci_jobs_are_unchanged_from_head(self):
        head = subprocess.run(
            ["git", "show", "HEAD:.github/workflows/ci.yml"],
            cwd=ROOT,
            capture_output=True,
            text=True,
        )
        if head.returncode != 0:
            self.skipTest("ci.yml not readable from git HEAD")
        before = yaml.safe_load(head.stdout)
        self.assertIn("action", self.doc["jobs"])
        self.assertEqual(self.doc["jobs"], before["jobs"])


class CnameTest(unittest.TestCase):
    def test_ac14_g_source_cname_is_the_domain(self):
        self.assertTrue(cname_ok(CNAME.read_text(encoding="utf-8")), CNAME)

    def test_ac14_g_built_dist_carries_the_cname(self):
        dist = Path(os.environ.get("SITE_DIST") or ROOT / "site" / "dist")
        if not dist.is_dir():
            self.skipTest(f"no built site at {dist}")
        self.assertTrue(cname_ok((dist / "CNAME").read_text(encoding="utf-8")))


if __name__ == "__main__":
    unittest.main()
