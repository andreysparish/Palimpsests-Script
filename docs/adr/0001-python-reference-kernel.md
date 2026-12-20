# 0001. The first kernel is a Python reference implementation

Status: accepted for the first stage. The language of the kernel that will run
is decided in 0002; this kernel stays as the reference.

## Context

The kernel is the trust boundary. A memory-safe compiled language is the right
home for it in the long run, and a kernel that must also run on a controller
points to C. Neither is needed to find out whether the design holds.

## Decision

The first kernel is written in Python, with no dependencies outside the
standard library, as the reference implementation of the kernel's rules.

- The rules are stated in tests, so a later kernel in another language is held
  to the same behaviour.
- The kernel is deterministic given its calls and its clock, so its journal can
  serve as a set of vectors for that later kernel.
- The parts that parse untrusted formats — model files, chat templates — are
  not in the kernel in any language; they live in actor processes.

## Consequences

- No claim of a minimal attack surface is made for this kernel.
- The interface between kernel and actors has to be written down in a way that
  does not depend on Python before a second kernel is started.
