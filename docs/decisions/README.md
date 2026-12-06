# Architecture decisions

One file per non-obvious decision: `NNNN-kebab-title.md`. Use `TEMPLATE.md`.

ADRs are written while the evidence is fresh, not at release time. If a decision changes, do not rewrite history — mark the old ADR `superseded by NNNN` and add a new one.

## Index

| ADR | Title | Status |
|---|---|---|
| 0001 | Slint license | accepted (MIT app + royalty-free Slint) |
| 0002 | Shadow strategy and renderer | proposed (M0-05; budget decision pending) |
| 0003 | iOS rotation, shell and Apple Events | planned (M0-07) |
| 0004 | Android emulator control | planned (M0-08) |
| 0005 | v1 visual decisions: Cloud palette, focus ring, Night key, icons | accepted (planning) |
| 0006 | Tray integration | proposed (M0-05; visual confirmation pending) |

## Rules

- State the decision in one sentence at the top.
- Include the evidence: commands, measured numbers, versions, links.
- List the consequences, including what gets worse.
- Name the alternatives that were rejected and why.
- Link the milestone task that implements it.
- ADRs 0001–0004 are required by the v1 definition of done.
