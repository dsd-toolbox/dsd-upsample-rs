# Reconcile, December 2026

Done by the Developer on 2026-12-03 from `RECONCILE-SURVEY.md` (survey of 2026-11-30).

## Code
- **Brought in:** nothing new. Every branch on the public history is already in main or is
  a pipeline/tooling branch that main already contains (`ci/lab-gates-main`, `pipeline/setup`,
  `ci/tag-no-schedule`, `ci/try-lane`, `docs/*` from 27-30 Nov).
- **Dropped as superseded** (content already in main; branch left in place, not deleted):
  `docs/macos-quarantine`, `docs/macos-quarantine-2`, `docs/macos-quarantine-3`
  (the sentence is in `docs/install/macos.md`), `rc/public-v0.1.1-noworkflows` (the 0.1.1
  release commit, tag `public-v0.1.1`), `docs/doi`, `docs/gh-auth`, `docs/musl-notes`.
- **Parked:** the branches on the old unrelated history and `docs/redate-1127`; one line
  each in [parked-work.md](parked-work.md).
- **Not moved under `archive/`:** the Developer may push only `feat/ fix/ docs/ rc/ launch`
  branches, so no branch was renamed. Nothing was deleted. The list above and in
  parked-work.md is the record; moving them is a one-time job for someone with the right.
- **Old repositories (`-dev`, `-work`):** proposal: archive them (read-only) once the owner
  has seen this page. Not done.

## Pull requests
- Internal #5 (Forgejo CI and candidate gate) targeted main, which is alive, so it was left
  open on 3 Dec. It has since been closed unmerged; its content reached main through the
  later pipeline pull requests.
- GitHub: no open pull requests, none from bots.

## Issues
- GitHub open issues: 0, so no twins are missing and no old-repository duplicates exist.
- Internal-only issues in this repository (#1 signing job, #2 channel mask, #3 salvage mode)
  are already here. Those listed under `aclater/agents` are the coordination tracker of
  other products and of the old process; they were not moved. The two for this product
  (#349, #311, #312: release brief, rc1, docs 0.1.1) are about the released 0.1.1 and need
  no move.

## Releases
Latest public tag `v0.1.1`; manifest and CHANGELOG on main say 0.1.1 (2026-11-26). They
agree. Open point: the tag and the assets were published 2026-11-27, the CHANGELOG says
26 Nov (`docs/redate-1127` would change it). Assumption: keep the published text; it is a
one-line change if the owner wants 27 Nov, but CITATION/DOI would have to follow.

## Decisions taken without the owner (undoable)
- Keep the 0.1.1 date as published (see Releases). Undo: merge `docs/redate-1127`.
- Old repositories: archiving is proposed, not done.

## Closing check, 2026-12-09
Checked again against the survey and current main before closing the reconcile issue:
- Every branch in the survey has a decision above or in parked-work.md. `main`,
  `public-main` and `public-v0.1.0` are the published history itself and need none.
- No open issue in this repository carries `blocked: after reconcile`, so no label had to
  be restored.
- Latest public tag `v0.1.1`; the manifest says 0.1.1 and the CHANGELOG holds the later
  work under "Unreleased". They agree.
- Still open, and not part of the reconcile itself: the move of parked and dropped
  branches under `archive/` (the checklist allows the list here instead) and the proposal
  to archive the old repositories. Neither blocks any work.
