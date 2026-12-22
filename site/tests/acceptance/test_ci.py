"""Acceptance of the site workflow, the ci.yml path filter and the Pages CNAME, black-box.

Run: python3 -m unittest discover -s site/tests/acceptance -p "test_*.py" -v
"""

import os
import unittest
from pathlib import Path

import yaml

ROOT = Path(__file__).resolve().parents[3]
WORKFLOWS = ROOT / ".github" / "workflows"
DIST = Path(os.environ.get("SITE_DIST") or ROOT / "site" / "dist")
PATHS = ["site/**", ".github/workflows/site.yml"]
NOT_PR = "github.event_name != 'pull_request'"


def load(name):
    return yaml.safe_load((WORKFLOWS / name).read_text(encoding="utf-8"))


def on(doc):
    return doc.get("on", doc.get(True))


def needs(job):
    n = job.get("needs", [])
    return [n] if isinstance(n, str) else list(n)


def uses(job, action):
    return [s for s in job.get("steps", []) if s.get("uses") == action]


class SiteWorkflow(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.doc = load("site.yml")
        cls.jobs = cls.doc["jobs"]

    def test_ac14_a_triggers(self):
        trig = on(self.doc)
        self.assertEqual(trig["push"]["branches"], ["master"])
        self.assertEqual(trig["push"]["paths"], PATHS)
        self.assertEqual(trig["pull_request"]["paths"], PATHS)
        self.assertIn("workflow_dispatch", trig)

    def test_ac14_b_workflow_permissions_read_only(self):
        self.assertEqual(self.doc["permissions"], {"contents": "read"})

    def test_ac14_c_check_job_runs_every_check(self):
        check = self.jobs["check"]
        self.assertNotIn("if", check)
        lines = [l.strip() for s in check.get("steps", []) for l in (s.get("run") or "").splitlines()]
        wanted = [
            "pnpm -C site install --frozen-lockfile",
            "pnpm -C site check",
            "pnpm -C site build",
            "pnpm -C site check:dist",
            "pnpm -C site check:layout",
        ]
        at = 0
        for cmd in wanted:
            hit = next((i for i in range(at, len(lines)) if lines[i] == cmd or lines[i].startswith(cmd + " ")), None)
            self.assertIsNotNone(hit, f"`{cmd}` runs after the previous check: {lines}")
            at = hit + 1
        self.assertNotEqual((check.get("permissions") or {}).get("pages"), "write")

    def test_ac14_d_build_job_uses_withastro_on_push_only(self):
        build = self.jobs["build"]
        self.assertIn("check", needs(build))
        self.assertEqual(str(build.get("if", "")).strip(), NOT_PR)
        steps = uses(build, "withastro/action@v6")
        self.assertEqual(len(steps), 1, "one withastro/action@v6 step")
        self.assertEqual((steps[0].get("with") or {}).get("path"), "site")

    def test_ac14_e_deploy_job_pages(self):
        deploy = self.jobs["deploy"]
        self.assertIn("build", needs(deploy))
        self.assertEqual(str(deploy.get("if", "")).strip(), NOT_PR)
        self.assertEqual((deploy.get("environment") or {}).get("name"), "github-pages")
        perms = deploy.get("permissions") or {}
        self.assertEqual(perms.get("pages"), "write")
        self.assertEqual(perms.get("id-token"), "write")
        self.assertEqual(deploy.get("concurrency"), {"group": "pages", "cancel-in-progress": False})
        self.assertEqual(len(uses(deploy, "actions/deploy-pages@v5")), 1, "one actions/deploy-pages@v5 step")
        self.assertNotIn("concurrency", self.doc)


class CiWorkflow(unittest.TestCase):
    def test_ac14_f_ci_ignores_site_paths(self):
        trig = on(load("ci.yml"))
        self.assertEqual(trig["push"]["paths-ignore"], PATHS)
        self.assertEqual(trig["pull_request"]["paths-ignore"], PATHS)
        self.assertEqual(trig["push"]["branches"], ["master", "main"])


class Cname(unittest.TestCase):
    def test_ac14_g_cname_in_source_and_dist(self):
        for path in (ROOT / "site" / "public" / "CNAME", DIST / "CNAME"):
            self.assertTrue(path.is_file(), f"{path} exists")
            self.assertIn(path.read_text(encoding="utf-8"), ("sendrook.dev", "sendrook.dev\n"), path)


if __name__ == "__main__":
    unittest.main()
