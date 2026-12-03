# Architecture

## Boundary

The probabilistic agent proposes an action. The deterministic runtime owns its
execution. Separating those responsibilities is the central design decision.

## Operation lifecycle

```text
received -> executing -> succeeded
                    |-> failed
                    `-> outcome_unknown -> succeeded / failed
```

`outcome_unknown` is a first-class state. A transport timeout is not proof that
an effect failed. Non-idempotent writes must not be retried merely because an
acknowledgement was lost.

## Identity

`operation_id` identifies one logical business effect, not one HTTP attempt.
Argument hashing alone cannot distinguish an accidental retry from two
legitimate identical payments, so the caller must mint and reuse the logical ID.

EffectGuard stores a canonical fingerprint of the workflow, tool, and arguments.
Reusing an operation ID with a different fingerprint is rejected as a conflict.

## Tool contract

Every registered tool declares:

- whether it is read-only or side-effecting;
- whether the provider accepts a native idempotency key;
- whether an ambiguous effect can be reconciled by operation ID;
- whether human approval is required.

Future contract capabilities will include precondition checks, compensation,
consistency windows, credential scopes, and data-classification policy.

## Planned production topology

```text
Agent/MCP client
      |
Rust HTTP/MCP gateway
      |
PostgreSQL effect ledger ---- OpenTelemetry collector
      |
leased worker pool
      |
external SaaS / cloud APIs
```

PostgreSQL will provide atomic insert/claim operations. Workers will use leases,
heartbeats, and fencing tokens so a stalled worker cannot later commit over a
new owner. API adapters will run under narrowly scoped credentials and, where
appropriate, inside Wasmtime components.

