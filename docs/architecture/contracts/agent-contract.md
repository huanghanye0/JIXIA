# Agent Contract

AI agents are first-class principals (`PrincipalKind::Agent`, prefix `agt_`)
with an explicit run lifecycle and bounded delegation. The contract is enforced
by the same PEP/PDP kernel as human requests, never by prompt instructions.

## Agent identity and runs

- Agent principals use `PrincipalKind::Agent` and `agt_` identifiers.
- `AgentRun` uses `AgentRunId` with prefix `run_` and the state machine frozen
  in [resource-reference.md](../../domain/resource-reference.md#agentrun-state-machine-reserved-contract).
- Terminal states are `completed`, `failed`, `cancelled` and `timed_out`.
- Illegal transitions return `INVALID_STATE_TRANSITION`.
- Each run carries a `correlation_id` shared by its audit records and events.

## Tool permission rules

1. Every tool invocation is mapped to a three-segment capability identifier
   (for example `space.content.read` or `space.content.publish`) before any
   side effect.
2. The PEP evaluates the PDP with the agent principal, agent kind, run space
   status, requested capability, assigned capabilities and active delegations.
3. Tool invocation proceeds only on `Allow`. A `Deny` returns a stable problem
   response and never performs the side effect.
4. A `RequireApproval` decision blocks execution until a structured approval is
   recorded and the PDP is re-evaluated at execution time.
5. All decisions produce audit records: `allow` commits in the business
   transaction; `deny` and `require_approval` use the dedicated audit sink.

## Delegation limits

- `max_depth = 1` is absolute. An agent cannot re-delegate a capability it
  received through delegation.
- Effective capabilities are attenuated:
  `Effective(Grant) subseteq Effective(Delegator) intersect Grant.capabilities`.
- Self delegation, expired grants, revoked grants and grants with
  `max_depth != 1` are rejected with `INVALID_DELEGATION`.
- A suspended or revoked delegator invalidates the grant.

## Indirect prompt injection defense

Content consumed from documents, tool results, web pages or other agents is
untrusted data. It cannot:

- create or modify policies;
- grant capabilities or extend delegations;
- select another tenant or principal;
- bypass explicit deny;
- write audit rows directly;
- change an agent run's status without passing the PDP.

High-risk actions require the `RequireApproval` gate. The PEP derives the
capability from the code path, not from model text. Prompts and model messages
are never persisted in audit logs or event payloads (D4).

## AgentRun transition table

| Current | Allowed next |
|---|---|
| `created` | `queued`, `cancelled` |
| `queued` | `running`, `cancelled`, `timed_out` |
| `running` | `waiting_for_tool`, `waiting_for_approval`, `paused`, `completed`, `failed`, `cancelled`, `timed_out` |
| `waiting_for_tool` | `running`, `failed`, `cancelled`, `timed_out` |
| `waiting_for_approval` | `running`, `failed`, `cancelled`, `timed_out` |
| `paused` | `running`, `cancelled`, `timed_out` |
| `completed` | none (terminal) |
| `failed` | none (terminal) |
| `cancelled` | none (terminal) |
| `timed_out` | none (terminal) |

## Contract artifacts

- Schemas: `contracts/schemas/v1/agent-run.schema.json`,
  `approval-request.schema.json`, `space-policy.schema.json`,
  `space-configuration.schema.json`.
- Rust types: `AgentRun`, `ApprovalRequest`, `AgentRunStatus` in
  `crates/contracts`.
- State machine PBT: `pbt_02_agent_run_state_machine`.
- Audit contract:
  [ADR 0004](../../decisions/0004-bidirectional-audit-channels-and-dedicated-audit-pool.md).
