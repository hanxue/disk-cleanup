# Subagents & model-cost strategy (Qoder)

Owner decision 2026-12-30: adopt Qoder-native subagents ("option C"), user-level, plus a
cheaper-tier IDE model switch for bulk work. This doc records what is actually possible in
Qoder, the three subagents we ship, and the cost levers.

## The key limitation (why this is not ZCode)

Qoder subagent definitions (`.qoder/agents/*.md` or `~/.qoder/agents/*.md`) support only
three frontmatter fields:

| Field | Required | Purpose |
|---|---|---|
| `name` | yes | unique id, lowercase + hyphens |
| `description` | yes | drives auto-delegation |
| `tools` | no | least-privilege allowlist |

**There is no `model:` field.** A Qoder subagent inherits the **global IDE-session model**.
This is the capability ZCode has (`~/.zcode/agents/*.md` pins `model:` / `thoughtLevel:`) and
Qoder does not. Consequences:

- We CANNOT route worker subagents to `qwen3.8-flash` per-agent.
- The only model-cost lever is the **global IDE model selector** — switching it changes the
  orchestrator and every subagent together.
- Therefore our savings come from **context isolation + tight contracts + least-privilege
  tools + parallel fan-out**, not from a cheaper per-agent model.

## The three subagents (project-level `.qoder/agents/`, promoted to user-level)

| Subagent | Role | Tools | Savings mechanism |
|---|---|---|---|
| `dc-implementer` | Bounded-spec implementation worker; no design/scope decisions | Read, Edit, Write, Grep, Glob, Bash | Isolates implementation churn; returns files-changed + verbatim acceptance output |
| `dc-verifier` | G0/G1 verification gate; runs build/test/smoke, evidence-backed verdicts | Read, Grep, Glob, Bash | Keeps logs out of the main context; PASS/FAIL only with pasted evidence |
| `dc-explorer` | Read-only recon; capped `file:line` summaries | Read, Grep, Glob | Prevents whole-file dumps from polluting orchestrator context |

All three bake in the project ground rules: cargo only via `scripts/build.ps1`, never delete
files, write only inside the project, tests use `data/test-tmp` (not the OS temp dir).

Priority: project-level `.qoder/agents/` wins inside this repo; the user-level copies cover
your other projects. Both are kept in sync by the install script below.

## Install / promote to user-level (owner-run)

The IDE sandbox cannot write to `~/.qoder`, so the agent authors the canonical copies under
`.qoder/agents/` (committed) and you promote them once:

```pwsh
pwsh -NoProfile -File scripts/install-qoder-agents.ps1            # install/update
pwsh -NoProfile -File scripts/install-qoder-agents.ps1 -Uninstall # remove user-level copies
```

Then reload the Qoder window. Re-run after any edit to the project copies.

## Cheaper-tier IDE model switch (the real cost lever)

Because subagents inherit the session model, bulk mechanical phases are cheapest when the
whole IDE session runs on a lower tier. Recommended rhythm:

- **Bulk worker phases** (many bounded `dc-implementer` tasks, verification runs): switch the
  Qoder model selector to a cheaper/faster tier. The orchestrator is also on that tier, but the
  work is well-specified, so a lower tier is sufficient.
- **Design / architecture / debugging / Phase-2 rule workshops**: switch back to the stronger
  tier — this is where reasoning quality matters and where the owner interacts.

The model selector lives in Qoder's chat/settings UI (exact label varies by Qoder version —
confirm in your build). It is a manual switch; nothing in this repo can set it, and there is
no per-conversation model pin available to the agent.

## Dispatch discipline (token-lean)

- Give each subagent a **self-contained** contract: goal, exact files, exact changes,
  acceptance command, report format. Subagents start fresh and cannot see this conversation.
- **Fan out in parallel** only when contracts are independent.
- Keep reports **bounded**: large logs go to files under `scripts/`; the report quotes only
  what verification needs.
- Decisions flow down (orchestrator → implementer); evidence flows up (implementer/verifier →
  orchestrator). No gate passes on a claim without pasted output.

## Related skills (available in this session)

- `agentic-engineering` — role→tier mapping + 15-minute task decomposition (design intent;
  the tier pinning it describes is a ZCode/API concept, not applicable to Qoder subagents).
- `cost-aware-llm-pipeline` — Qwen tier routing for LLM API calls made by *code we build*
  (the `dc-llm` advisory path), NOT for Qoder's own subagents.
- `wrap-agent-skill` — canonical skill syncing across harnesses (`~/.agents/skills` →
  `~/.qoder-cn/skills`, etc.).
