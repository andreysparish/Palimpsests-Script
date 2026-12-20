# Palimpsests Script

A kernel for running several AI models together under control.

Models of different kinds — language, perception, fast decision loops — run as
separate actors. They never talk to each other directly: every message, every
change to shared memory, every tool call and every stop goes through one small
kernel, which checks it against a policy and records it before it takes effect.

**Status: pre-alpha.** The kernel works against stub actors. No model runs
under it yet, and the journal is a development sink, not a tamper-evident log.

## What is here

| Part | What it does |
|---|---|
| `kernel` | The single point of passage. Checks, records, then delivers |
| `policy` | Topology and stops as data: who may message whom, write where, call what, ask to stop whom |
| `policy.check` | Checks a policy before a run; a policy with findings does not start |
| `watchdog` | The full manual stop: always available, latching, independent of the journal |
| `journal` | The seam every decision is written through before it takes effect |
| `model` | Actor manifests, typed messages, schemas |

## Rules the kernel keeps

1. Actors have no direct channels.
2. The record comes before the effect. If the journal cannot be written, the
   kernel puts every actor in its safe state and stops serving.
3. Whatever the policy does not allow is denied, and the denial is recorded.
4. Only the kernel stops actors. An actor can ask; the kernel decides, and a
   refusal is recorded too. Stops only escalate: a weaker one never loosens a
   stronger one.
5. A human can always stop everything. No policy can switch that off, and a
   full stop ends the run.
6. Data that came from outside keeps a label, and the label follows it through
   messages, the shared board and tool results. An actor holding such data
   cannot call tools, have others stopped, or raise a signal that stops anyone.
7. Data crosses the kernel by value. What a receiver gets is a copy the sender
   can no longer change.
8. There are no models in the kernel, the watchdog or a fallback actor.

## What it does not do yet

- Callers name themselves. Keeping one actor from acting as another is the job
  of the process boundary, where each actor gets its own channel to the
  kernel. That boundary is not built.
- The journal is not tamper-evident.
- Nothing here runs a model.

## Try it

```
pip install -e ".[dev]"
pscript demo
```

The demo runs three stub actors and prints the journal: an exchange, a tool
call that labels the actor who made it, two denials, a stop request the kernel
refuses and one it honours.

```
pscript check policy.toml planner.toml worker.toml reader.toml
```

checks a policy against actor manifests and lists what is wrong with it.

## Develop

```
ruff check . && ruff format --check .
pytest --cov
bandit -q -c pyproject.toml -r src
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for how changes are made and reviewed.

## Related

Palimpsests Script belongs to the same family as
[Palimpsests](https://github.com/Assault-Consulting/Palimpsests), whose PALA-1
audit format the production journal will write.

## Licence

No licence has been chosen yet. Until a `LICENSE` file is added to this
repository, no licence is granted.

---

Prepared using an AI assistant.
