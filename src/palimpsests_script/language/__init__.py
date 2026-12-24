"""An actor that is a language model: it writes its messages token by token.

Three things make it an actor of this kernel and not a model with a pipe:

- before every pass over its model it asks the kernel whether it may go on
  (`step`), so a stop reaches it between two passes and a budget on its
  steps is kept by the kernel, not by the actor;
- what it writes is held to the form of the message it is to send, token by
  token, so the message it hands the kernel is always one the kernel can
  read (see `grammar`);
- which token comes next is chosen by a rule that is written down and has
  no chance in it, so the same model given the same messages writes the
  same reply.

The model itself is reached through a few primitives (`backend`): turning
text into tokens and back, and one pass that gives a score for every token.
A model with no weights, for trying the rest without one, is in `toy`.
"""
