# Fix note 0004 — C-47: a Tip client can miss the first `UserLayerChanged` after its Welcome

> **Tier / path:** Standard SDLC — Fix Path, step 1 (Architect)
> **Branch / worktree:** `claude/fix-c47-subscribe-race` — `/home/user/wt-c47` (from `main` `227bdfc`)
> **Design:** `design.md` revision 4 (approved). This fix does not edit it.
> **File name:** this note is `fix_notes/0004-…`, not `fix_note.md`, because open PR #11 rewrites `fix_note.md` (note 0003).
> **Date:** 2026-12-28
> **Status:** APPROVED by the user on 2026-12-28 ("核准"). A test seam (§6 option a) is not approved; ask first

## 1. The defect

In `crates/rpy-broker/src/server.rs`, `run_connection` does three things in this order for an accepted client:
1. reads `service.generation()` (it takes and releases the service lock) and sends `Response::Welcome { generation: g }`;
2. only then, for a Tip client, calls `service.subscribe(tx)` (it takes the lock again);
3. enters the loop that drains the subscription queue and serves requests.

`publish` (`service.rs`) runs under the same lock and pushes `UserLayerChanged { generation: g+1 }` only to the subscribers listed *at that moment*. If another connection's Learn, Forget, Import, Clear or Restore publishes between steps 1 and 2, the new Tip client already holds Welcome with `g`, is not yet subscribed, and never gets a push for `g+1`. It learns of a change only at the next publish, which may never come.

- **Pre-existing** since `3a29741` (2026-12-05). The dependency PRs #5–#8 changed nothing under `crates/`.
- **Seen once (likely, not proven):** main CI run 52248736186 on `227bdfc`, `c47_user_layer_published_and_regenerated` (`tests/acceptance/tests/broker.rs`) failed with "UserLayerChanged pushed to every Tip client within 1 s". That test connects `watcher`, then makes exactly one Learn on another connection. If the broker's thread for `watcher` is descheduled between Welcome and `subscribe`, the single publish is missed exactly as above. The same test passed twice in PR #10's CI with the same dependency versions. Nothing in the log proves this race caused that failure; it is the only cause found by reading the code.
- **User impact: low.** `rpy-tip` `broker_link.rs` sets `layer_stale = true` on every connect and fetches `GetUserLayer` on the same connection before using the layer, and that request is served after `subscribe`. A missed push therefore costs at most one stale layer until the next change. The defect is a contract violation and a source of flaky CI, not a visible IME failure.

**How to reproduce (Windows):** start a broker; keep several Tip connections sending `Learn` continuously; repeatedly connect a new Tip client, read Welcome (`g`), and read its first `UserLayerChanged`. Sometimes the first one has a generation of `g+2` or higher: `g+1` was never pushed to it. See §6 for the test form.

## 2. Clauses the defect violates

| ID | What it requires | How it is violated |
|---|---|---|
| **C-47** (3rd bullet) | After every successful Learn, Forget, Import, Clear or Restore, a new generation is published within 1 s and `UserLayerChanged` is pushed to **every Tip client** | A Tip client that has its Welcome but is not yet subscribed is a Tip client, and it gets no push for that publish |
| R-04 (traceability only) | Learned user dictionary | Covered through C-47; not separately violated |

C-48 (handshake: Hello first, Welcome as the reply) is **not** violated today and must stay true after the fix (§4).

## 3. Intended correction (WHAT, not HOW)

For every accepted **Tip** connection, the broker must guarantee:
- **R1 — no gap.** Every generation published after the generation in that connection's Welcome results in a `UserLayerChanged` on that connection (as long as the connection is open and its queue is not full, which is unchanged behaviour). Equivalently, the subscription is in place no later than the moment the Welcome generation is read.
- **R2 — Welcome first.** Welcome is still the first frame the client receives; no `UserLayerChanged` is written before it.
- **R3 — harmless duplicates allowed.** A `UserLayerChanged` whose generation is less than or equal to the Welcome generation may arrive after Welcome. Clients already tolerate it (`broker_link.rs` only sets `layer_stale`; `Client` queues it as a notification).
- **R4 — no leak.** If the Welcome cannot be sent, or the connection ends on any path, the subscription ends with the connection (today an early return after Welcome would skip `unsubscribe`).
- **R5 — only accepted Tip clients subscribe.** Ctl clients, refused clients (E-17, E-18) and clients that never complete Hello never subscribe and never receive `UserLayerChanged`.

The Coder chooses how (for example, subscribing and reading the generation in one locked step); the ordering of "subscribe" and "read generation" is the point of R1.

## 4. What must not change

- The wire protocol, `Request`/`Response` types, `PROTOCOL_VERSION`, frame limits (C-46), and every public signature (A.1, A.5).
- The handshake order and its error replies (C-48: E-17, E-18), the identity checks, the rate limit (C-49), `MAX_CONNECTIONS` (64), `NOTIFY_QUEUE_CAP` (64) and the drop-when-full policy.
- `publish` semantics (one generation per mutation, under the lock) and the 1 s bound.
- No change to `rpy-core`, `rpy-tip`, `rpy-ctl`, the installer or CI.

## 5. Blast radius

- **Code that may change:** `crates/rpy-broker/src/server.rs` → `run_connection`; and, if the Coder wants an atomic step, the crate-private `Service` methods `subscribe` / `generation` / `unsubscribe` in `crates/rpy-broker/src/service.rs` (the `service` module is private to the crate). Broker unit tests in `service_tests.rs` may be updated or extended to match.
- **Callers:** `run_connection` is called only from the accept worker (`server.rs` ~line 694). `Service::subscribe`, `unsubscribe` and `generation` are called only from `run_connection` and `service_tests.rs`.
- **Dependants (behaviour restored, no change to them):** `rpy-core::ipc::Client::connect`/`connect_expected` (expects Welcome first, line ~687) and `poll_notification`; `rpy-tip` `broker_link.rs` (`poll`, `user_layer`); `rpy-ctl` (Ctl, must keep getting no pushes); acceptance tests `c47_*` and `c49_e18_learn_rate_limit` in `broker.rs`.
- **Tests:** new reproducing tests in `tests/acceptance/` (Reviewer, step 2). No existing test changes.

## 6. Reproducing tests the Reviewer should lock (step 2)

**Seam check.** There is no existing seam: `Service` is crate-private, the acceptance crate sees only `rpy_broker::start` and the pipe, and the Welcome write cannot be stalled by the client (64 KiB pipe buffers, a ~60-byte frame). The race window itself is microseconds. A deterministic red test therefore needs a product seam; a **statistically reliable** black-box test does not, because the window can be hit by saturating the service lock (below). I recommend the black-box test.

1. **`c47_tip_client_gets_every_publish_after_its_welcome`** (Windows, `broker.rs`, uses `TestBroker`, `RawPipe`, `wire`).
   - **Load:** about 32 *publisher* Tip connections (RawPipe), each sending `Learn` for the same valid record in a loop and reading its replies; `Error{E-18}` from the per-client 50/s limit and any `UserLayerChanged` are ignored. Repeating one record is enough: every successful Learn increments the count and publishes (`store.rs` `learn`, `service.rs` `learn`). Each publish holds the service lock for a SQLite commit, a layer compile and a section create, so with ~32 × 50/s the lock is almost always held with other publishers queued. Then, when a probe's thread releases the lock after reading the generation, a queued publisher usually takes it before the probe can subscribe.
   - **Probes:** about 8 threads, each repeatedly: open a RawPipe, send `Hello{PROTOCOL_VERSION, Tip}`, require the first frame to be `Welcome{g}`, then read frames until the first `UserLayerChanged{h}` (within 1 s plus margin), assert **`h <= g + 1`**, and drop the pipe. Run until a total of ~400 probes or ~20 s. The test fails on the first probe with `h > g+1`, naming C-47.
   - **Limits:** 32 + 8 = 40 open connections, below the 64 limit with room for slots that close late. The probe's *first* notification can never be dropped by the queue limit (its queue is empty when it subscribes), so drops cannot cause a false failure.
   - **Why it passes reliably after the fix:** with R1, `g+1` is queued on the probe's connection before any later generation, so the first notification is at most `g+1` (or `≤ g` under R3) on every run — the oracle has no false red.
   - **Why it is red on the current code:** expected to hit the window on a large share of probes under saturation. This is reasoned, **not measured**: no Windows machine is available here, and tests run only on `windows-2025` CI. The Reviewer must confirm red on CI on this branch (a few runs, recording the share of failing probes) before locking. If the red rate is too low, raise the publish cost (for example `Import` a few thousand entries first so each compile is slower) or the publisher count, within the 64-connection limit.
2. **`c48_c47_welcome_is_first_frame_under_publish_load`** (guard, green today): the same load; every probe's first frame is Welcome (R2). Can share the run with test 1.
3. **`c47_ctl_client_gets_no_user_layer_changed`** (guard, green today): under the same load, a Ctl RawPipe receives no `UserLayerChanged` for 1 s (R5).

R4 (no leak on a failed Welcome write) is not reachable black-box; it is for the Auditor's review and, if the Coder adds one, a broker unit test.

**If a reliable red is not achieved on CI**, the options are: (a) a feature-gated test seam in `rpy-broker` that pauses between reading the generation and subscribing (precedent: the `test-seam` feature in `rpy-tip`, baseline `913ad5b`); this adds a cargo feature and CI wiring and should be approved by the user; or (b) lock test 1 as a stress test whose red is shown on CI before the fix, accepting that it is probabilistic.

## 7. Why this qualifies for the Fix path

| Rule (standard_sdlc.md, Fix Path) | Holds? | Reason |
|---|---|---|
| An existing clause describes the correct behaviour | **Yes** | C-47: `UserLayerChanged` is pushed to every Tip client after every publish |
| Section A does not change | **Yes** | No interface, error or invariant changes; only the order of internal steps |
| No schema or data migration | **Yes** | — |
| No new dependency | **Yes** | Unless option (a) in §6 is taken (a cargo feature, not a dependency) |
| No trust-boundary change | **Yes** | TB-2 checks (C-48, C-49, C-46) are untouched; subscription stays after authorisation |

**Conclusion:** it qualifies.

## 8. Other observations (not part of this fix)

- A full queue (64) drops a push for a lagging client. The client still has 64 queued notifications to read, so it still learns the layer changed; not treated as a defect here.
