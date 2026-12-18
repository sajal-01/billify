# How to run these prompts

1. Copy the `plan-docs` folder into the Billify repo root. Also add your old `invoice-templates-spec.md` to `plan-docs/` and its P00 to P13 prompts to `plan-docs/prompts/`. Commit.
2. For each prompt: new branch, fresh Claude Code session, then paste:

       Read plan-docs/busy-features-spec.md and plan-docs/busy-prompts/B00.md, then execute it. Show me your plan before editing.

3. Review the plan, approve, check the acceptance items in the running app, then merge.

Order: B00, B01, B02, old P02 to P05, B03 to B11, old P06 to P11, B12 to B15.
B01 and B02 are time-bound (1 January 2027).
