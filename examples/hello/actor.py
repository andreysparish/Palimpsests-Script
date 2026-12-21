"""A stand-in for a model: an actor that speaks to the kernel and nothing else.

It is started by the run with its role as the only argument. Everything it
does goes through its standard input and output, as frames: four bytes of
length, little-endian, then that many bytes of JSON. It never says who it is:
the kernel knows by the pipe.
"""

import json
import struct
import sys
import time


def call(op: str, **fields: object) -> dict:
    """Ask the kernel for one thing and wait for its answer."""
    call.count += 1
    request = json.dumps({"id": call.count, "op": op, **fields}).encode()
    sys.stdout.buffer.write(struct.pack("<I", len(request)) + request)
    sys.stdout.buffer.flush()
    (length,) = struct.unpack("<I", sys.stdin.buffer.read(4))
    return json.loads(sys.stdin.buffer.read(length))


call.count = 0


def receive(wait: float = 10.0) -> dict:
    """Wait for the next message. Asking is all an actor can do: there is no push.

    It does not wait for ever: if the other actor is gone, this one ends with a failure.
    """
    until = time.monotonic() + wait
    while True:
        if time.monotonic() > until:
            raise SystemExit("no message came")
        answer = call("recv")
        if answer["r"] != "ok":
            raise SystemExit(f"recv: {answer['r']}")
        if answer["v"] is not None:
            return answer["v"]
        time.sleep(0.05)


def planner() -> None:
    call("send", to="worker", schema="task/1", body={"text": "say hello"})
    receive()


def worker() -> None:
    task = receive()
    call("send", to="planner", schema="report/1", body={"text": f"hello, as asked: {task['body']['text']}"})
    # Not allowed by the policy, to show a refusal on the record.
    call("send", to="planner", schema="task/1", body={"text": "now you"})


if __name__ == "__main__":
    {"planner": planner, "worker": worker}[sys.argv[1]]()
