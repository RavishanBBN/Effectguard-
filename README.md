# EffectGuard

EffectGuard is a durable side-effect execution boundary for AI agents. It sits
between an agent and external APIs and prevents an uncertain model/network retry
from silently becoming a duplicate charge, message, ticket, or deployment.

It is deliberately **not another agent framework**. Models may plan with any
framework. EffectGuard owns the deterministic commit boundary.

## The invariant

Every logical side effect has an explicit `operation_id`. A retry must reuse that
ID. EffectGuard persists the intent before execution, rejects an ID reused with
different arguments, forwards the ID as the provider's idempotency key when
supported, and records ambiguous timeouts as `outcome_unknown` instead of blindly
retrying.

```text
agent -> proposed tool call -> EffectGuard -> policy -> external API
                              |     |
                              |     +-> idempotency / reconciliation
                              +--------> durable effect ledger
```

## Current vertical slice

- Typed tool-effect contracts.
- Canonical request fingerprints.
- Concurrent deduplication by logical operation ID.
- Explicit `outcome_unknown` state.
- Provider reconciliation without repeating the effect.
- HTTP API.
- Deterministic payment-provider simulator with fault injection.
- Tests for duplicate suppression, ID conflicts, and lost acknowledgements.

The current store is in-memory so the state machine can be validated first.
PostgreSQL durability is the next milestone.

## Run

```bash
cargo run
```

Submit an effect:

```bash
curl -X POST http://127.0.0.1:3000/v1/operations \
  -H 'content-type: application/json' \
  -d '{
    "operation_id":"op_demo_1",
    "workflow_id":"wf_demo",
    "tool":"payments.charge",
    "arguments":{"amount":4200,"currency":"USD","fault":"timeout_after_commit"}
  }'
```

The simulated provider commits the payment and loses the acknowledgement. The
response is `outcome_unknown`, not a false failure and not an automatic retry.

Reconcile it safely:

```bash
curl -X POST http://127.0.0.1:3000/v1/operations/op_demo_1/reconcile
```

## Research direction

**Question:** Can capability-aware effect contracts reduce duplicates and
omissions under realistic agent/API failures compared with model-directed and
generic retry policies?

The benchmark will inject lost acknowledgements, late commits, redelivery,
eventual consistency, rate limiting, malformed responses, and process crashes.
It will compare:

1. Blind exponential retry.
2. An LLM choosing whether to retry.
3. Static idempotency-key middleware.
4. EffectGuard's contract-aware commit and reconciliation protocol.

Primary metrics are duplicate effects, omitted effects, false success reports,
recovery latency, human escalations, and runtime overhead.

