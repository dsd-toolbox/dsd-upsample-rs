"""Checks of pipeline.py that need no server: python3 -I -B .forgejo/pipeline/selftest_pipeline.py"""
import importlib.util
import pathlib
import unittest

spec = importlib.util.spec_from_file_location("pipeline", pathlib.Path(__file__).with_name("pipeline.py"))
pl = importlib.util.module_from_spec(spec)
spec.loader.exec_module(pl)

ng_spec = importlib.util.spec_from_file_location("nightly_gate", pathlib.Path(__file__).with_name("nightly_gate.py"))
ng = importlib.util.module_from_spec(ng_spec)
ng_spec.loader.exec_module(ng)

HEAD, OLD = "a" * 40, "b" * 40


def review(user, state, commit):
    return {"user": {"login": user}, "state": state, "commit_id": commit}


def want(reviews, reviewers=("a", "b"), author="c", asked=()):
    done = pl.approvers(pl.latest_reviews(reviews), HEAD, author, list(reviewers))
    return [u for u in reviewers if u != author and u not in asked and u not in done]


def job(name, state):
    return {"name": name, "conclusion": state}


class NightlyArmAdvisory(unittest.TestCase):
    RUN_FAILED = {"id": 1, "conclusion": "failure"}

    def test_arm_failure_with_green_verdict_files_nothing(self):
        jobs = {"jobs": [job("verdict", "success"), job("arm64", "failure")]}
        self.assertEqual(ng.gate_result(self.RUN_FAILED, jobs), "pass")
        self.assertEqual(ng.decide(ng.gate_result(self.RUN_FAILED, jobs), True), "none")

    def test_arm_pending_with_green_verdict_files_nothing(self):
        jobs = [job("verdict", "success"), {"name": "arm64", "status": "waiting"}]
        self.assertEqual(ng.gate_result({"id": 1, "status": "running"}, jobs), "pass")

    def test_red_verdict_files_one(self):
        jobs = [job("verdict", "failure"), job("arm64", "success")]
        self.assertEqual(ng.decide(ng.gate_result(self.RUN_FAILED, jobs), True), "red")

    def test_verdict_not_finished_is_not_judged(self):
        jobs = [{"name": "verdict", "status": "running"}, job("arm64", "failure")]
        self.assertIsNone(ng.gate_result(self.RUN_FAILED, jobs))

    def test_unreadable_jobs_fall_back_to_run(self):
        self.assertEqual(ng.gate_result(self.RUN_FAILED, None), "fail")

    def test_old_candidates_are_not_flagged(self):
        now = ng._epoch("2026-12-20T06:47:00+00:00")
        tags = [{"name": n, "commit": {"sha": n, "created": "2026-12-14T10:00:00+01:00"}} for n in ("v0.2.0-rc3", "v0.2.0-rc2", "v0.2.0-rc1")] * 20
        self.assertEqual(ng.arm_overdue(tags, lambda sha: [], now), [])

    def test_new_candidate_without_arm_is_flagged_once_old_enough(self):
        tags = [{"name": "v0.3.0-rc1", "commit": {"sha": "s1", "created": "2026-12-20T00:00:00Z"}}, {"name": "v0.3.0", "commit": {"sha": "s2", "created": "2026-12-20T00:00:00Z"}}]
        self.assertEqual(ng.arm_overdue(tags, lambda sha: [], ng._epoch("2026-12-21T00:00:00Z")), [])
        self.assertEqual(ng.arm_overdue(tags, lambda sha: [], ng._epoch("2026-12-22T01:00:00Z")), [("v0.3.0-rc1", "s1")])
        self.assertEqual(ng.arm_overdue(tags, lambda sha: [{"context": "candidate-gate / arm"}], ng._epoch("2026-12-22T01:00:00Z")), [])


class Selftest(unittest.TestCase):
    def test_approved_reviewer_is_not_asked_again(self):
        self.assertEqual(want([review("a", "APPROVED", HEAD)]), ["b"])

    def test_stale_approval_is_asked_again(self):
        self.assertEqual(want([review("a", "APPROVED", OLD)]), ["a", "b"])

    def test_change_request_is_asked_again(self):
        self.assertEqual(want([review("a", "REQUEST_CHANGES", HEAD)]), ["a", "b"])

    def test_dismissed_approval_is_asked_again(self):
        self.assertEqual(want([dict(review("a", "APPROVED", HEAD), dismissed=True)]), ["a", "b"])

    def test_evaluate_counts_the_same_approvals(self):
        state, _ = pl.evaluate(["x"], [], [review("a", "APPROVED", HEAD)], HEAD, "c", ["a", "b"], 2)
        self.assertEqual(state, "pending")
        both = [review("a", "APPROVED", HEAD), review("b", "APPROVED", HEAD)]
        state, _ = pl.evaluate(["x"], [], both, HEAD, "c", ["a", "b"], 2)
        self.assertEqual(state, "success")

    def test_verdict_counts_only_from_the_verdict_account(self):
        def st(i, who, state, ctx="candidate-gate / verdict"):
            return {"id": i, "context": ctx, "status": state, "creator": {"login": who}}
        gate, acct = "candidate-gate / verdict", "gate-verdict"
        self.assertIsNone(pl.gate_verdict([st(1, "gitea-actions", "success")], gate, acct))
        self.assertIsNone(pl.gate_verdict([{"id": 1, "context": gate, "status": "success"}], gate, acct))
        mixed = [st(1, acct, "failure"), st(2, "gitea-actions", "success")]
        self.assertEqual(pl.gate_verdict(mixed, gate, acct), "failure")
        self.assertEqual(pl.gate_verdict([st(2, acct, "success"), st(1, acct, "failure")], gate, acct), "success")
        self.assertIsNone(pl.gate_verdict([st(1, acct, "success", "other")], gate, acct))

    def test_github_checks_count_only_from_the_checks_account(self):
        def st(i, who, state, desc=""):
            return {"id": i, "context": "github-checks", "status": state, "description": desc,
                    "creator": {"login": who}}
        acct = "merge-bot"
        self.assertEqual(pl.github_from_status([st(1, "gitea-actions", "success")], acct), ("absent", ["gitea-actions"]))
        self.assertEqual(pl.github_from_status([{"id": 1, "context": "github-checks", "status": "success"}], acct),
                         ("absent", []))
        mixed = [st(1, acct, "failure", "red: codeql"), st(2, "gitea-actions", "success")]
        self.assertEqual(pl.github_from_status(mixed, acct), ("red", ["codeql"]))
        self.assertEqual(pl.github_from_status([st(1, acct, "pending"), st(2, acct, "success")], acct), ("ok", []))

    def test_issue_prefix_closes_older_red_check_issues_of_other_commits(self):
        self.assertEqual(pl.issue_prefix("GitHub checks red on 1234abcd: codeql"), "GitHub checks red on 1234abcd:")
        self.assertEqual(pl.issue_prefix("Release preparation: 1.2.3"), "Release preparation:")
        self.assertIsNone(pl.issue_prefix("something else"))

        class Fake:
            def __init__(self):
                self.closed, self.opened = [], []

            def pages(self, path):
                return [{"number": 1, "title": "GitHub checks red on 11111111: codeql"}]

            def call(self, method, path, body=None):
                (self.closed if method == "PATCH" else self.opened).append(path)
                return 201, {"id": 1}

        api = Fake()
        pl.issue_once(api, "o/r", "GitHub checks red on 22222222: codeql", "b", [])
        self.assertEqual(api.closed, [])
        pl.issue_once(api, "o/r", "GitHub checks red on 11111111: msrv", "b", [])
        self.assertEqual(api.closed, ["/repos/o/r/issues/1"])

    def test_security_posts_a_red_status_on_any_error(self):
        posted = []

        class Fake:
            def __init__(self, *a):
                pass

            def get(self, path, raw=False):
                return {"head": {"sha": HEAD}, "base": {"sha": OLD, "ref": "main"}, "user": {"login": "c"}}

            def file(self, *a):
                raise ZeroDivisionError("unexpected")

            def call(self, method, path, body=None):
                posted.append(body)
                return 201, {}

        old = pl.Api
        pl.Api = Fake
        try:
            pl.cmd_security({"API": "x", "TOKEN": "t", "REPO": "o/r", "PR": "1"})    # the red status was posted (201): the job itself passes
        finally:
            pl.Api = old
        sec = [b for b in posted if b["context"] == "security-approvals"]
        self.assertEqual(sec[0]["state"], "failure")


if __name__ == "__main__":
    unittest.main()
