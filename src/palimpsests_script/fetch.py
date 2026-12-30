"""A model's file fetched from the network, under a policy of its own.

Nothing in a run reaches the network: not the kernel, not an actor. A
model's file is brought to the machine before any run, by this program,
and only if a policy says it may be: a file apart from every run's
policy, which whoever keeps the machine writes. With no such file, or
with one that does not say `allow = true`, nothing is fetched.

The policy names the hosts a fetch may be asked of (`hosts`) and the
hosts it may be sent on to (`through`); every step of the way is held
against them, by name, with no patterns. It says how large a file may be,
and whether the file's SHA-256 must be given beforehand (`pinned`, which
it is unless the policy says otherwise): what comes is then held against
it, and what does not agree is not kept.

    version = 1
    allow = true
    hosts = ["huggingface.co"]
    through = ["cdn-lfs.huggingface.co"]
    at_most_gb = 20
    pinned = true

What was fetched is written down twice: beside the file, in
`<name>.origin.json`, where it came from, how large it is and its
SHA-256; and as a line in a log (`fetched.jsonl` in the same directory
unless another is named), which also holds what the policy, or what
came, refused, and why. An address is written without what follows a
`?` in it: that part can hold what lets its bearer in.
Neither is a journal: they are not chained, and whoever can write there
can change them. They say where a file came from to one who trusts the
directory; the SHA-256 is what can be checked again.

Only `https` is spoken, to port 443, with the machine's own certificates.
Nothing is sent to the host but the request: no name, no password, no
cookie. What comes must begin as a model's file does, and come no slower
than a file does. A file is written under a name of its own while it
comes and given its name only when it is whole; one that is there already
is not written over.
"""

from __future__ import annotations

import contextlib
import hashlib
import http.client
import json
import os
import re
import shutil
import ssl
import time
import tomllib
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable, Iterator, Mapping
from dataclasses import dataclass, field
from pathlib import Path
from typing import Protocol

from .errors import ScriptError
from .journal import FileJournal

# How many times a fetch may be sent on.
SENT_ON_AT_MOST = 5
# How large a file may be when the policy does not say: 20 GB.
AT_MOST_GB = 20
AT_MOST_GB_AT_MOST = 1000
# How much is read at once.
AT_ONCE = 1 << 20
# How long the host may be silent.
WAITS_S = 60
# What comes slower than this, reckoned over this long, is not waited for: 8 KiB a second, over two minutes.
SLOWEST = 8 * 1024
SLOW_S = 120
# How a model's file begins: GGUF, and whisper.cpp's own.
BEGINNINGS = (b"GGUF", b"lmgg")
# How long a policy file may be.
POLICY_AT_MOST = 64 * 1024
HOSTS_AT_MOST = 64

_HOST = re.compile(r"[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?(\.[a-z0-9]([a-z0-9-]{0,61}[a-z0-9])?)+")
_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,119}")
_SHA256 = re.compile(r"[0-9a-f]{64}")
_DEVICES = {"con", "prn", "aux", "nul", *(f"com{n}" for n in range(10)), *(f"lpt{n}" for n in range(10))}
# An address as it is written: https, and nothing but plain letters and signs after.
_WRITTEN = re.compile(r"https://[!-~]+")
# What a model's file is called: as llama.cpp and whisper.cpp read them.
ENDINGS = (".gguf", ".bin")
_KEYS = {"version", "allow", "hosts", "through", "at_most_gb", "pinned"}
_SENT_ON = {301, 302, 303, 307, 308}


class FetchRefused(ScriptError):
    """A fetch that the policy, or what came, does not allow."""


@dataclass(frozen=True)
class FetchPolicy:
    """What may be fetched: nothing, unless `allow`."""

    allow: bool = False
    hosts: tuple[str, ...] = ()
    through: tuple[str, ...] = ()
    at_most_bytes: int = AT_MOST_GB * 10**9
    pinned: bool = True

    def shown(self) -> dict[str, object]:
        return {
            "allow": self.allow,
            "hosts": list(self.hosts),
            "through": list(self.through),
            "at_most_bytes": self.at_most_bytes,
            "pinned": self.pinned,
        }


def _is_host(host: str) -> bool:
    """A host's name, whole and in small letters: not an address in numbers."""
    if len(host) > 253 or not _HOST.fullmatch(host):
        return False
    last = host.rsplit(".", 1)[-1]
    return not (last.isdigit() or last.startswith("0x"))


def _hosts(given: object, key: str) -> tuple[str, ...]:
    if not isinstance(given, list) or len(given) > HOSTS_AT_MOST:
        raise ScriptError(f"{key}: a list of at most {HOSTS_AT_MOST} hosts' names")
    for host in given:
        if not isinstance(host, str) or not _is_host(host):
            raise ScriptError(
                f"{key}: {host!r} is not a host's name: whole, in small letters, with no pattern, port or path"
            )
    return tuple(dict.fromkeys(given))


def parse_policy(text: str) -> FetchPolicy:
    """The policy a file's text says. What it does not say is refused or is the careful choice."""
    try:
        said = tomllib.loads(text)
    except tomllib.TOMLDecodeError as error:
        raise ScriptError(f"the fetch policy is not TOML: {error}") from error
    unknown = sorted(set(said) - _KEYS)
    if unknown:
        raise ScriptError(f"the fetch policy says what is not known here: {', '.join(unknown)}")
    if type(said.get("version")) is not int or said["version"] != 1:
        raise ScriptError("the fetch policy is to say `version = 1`")
    for key in ("allow", "pinned"):
        if not isinstance(said.get(key, False), bool):
            raise ScriptError(f"{key}: true or false")
    size = said.get("at_most_gb", AT_MOST_GB)
    if isinstance(size, bool) or not isinstance(size, int) or not 1 <= size <= AT_MOST_GB_AT_MOST:
        raise ScriptError(f"at_most_gb: a whole number from 1 to {AT_MOST_GB_AT_MOST}")
    hosts = _hosts(said.get("hosts", []), "hosts")
    through = _hosts(said.get("through", []), "through")
    allow = said.get("allow", False)
    if allow and not hosts:
        raise ScriptError("the fetch policy allows fetching and names no host to fetch from")
    return FetchPolicy(allow, hosts, through, size * 10**9, said.get("pinned", True))


def read_policy(file: Path | None) -> FetchPolicy:
    """The policy in a file. No file named is a policy that allows nothing; one named is to be there."""
    if file is None:
        return FetchPolicy()
    try:
        with open(file, "rb") as held:
            data = held.read(POLICY_AT_MOST + 1)
    except OSError as error:
        raise ScriptError(f"{file}: cannot be read: {error}") from error
    if len(data) > POLICY_AT_MOST:
        raise ScriptError(f"{file}: longer than a fetch policy is")
    try:
        return parse_policy(data.decode("utf-8-sig"))
    except UnicodeDecodeError as error:
        raise ScriptError(f"{file}: not text") from error


@dataclass
class Answer:
    """What a host answered: how, with what said about it, and what it sends."""

    status: int
    headers: Mapping[str, str]
    body: Iterator[bytes]
    close: Callable[[], None] = field(default=lambda: None)


class Web(Protocol):
    def ask(self, url: str) -> Answer:
        """Ask for what is at an `https` address, once, without being sent on.

        What the answer sends comes a piece at a time, each as soon as the host
        sent it. Its `close` may be called more than once.
        """


class _NotSentOn(urllib.request.HTTPRedirectHandler):
    """Being sent on is this program's to weigh, one step at a time."""

    def redirect_request(self, req, fp, code, msg, headers, newurl):
        return None


class TheWeb:
    """The network, as the machine reaches it: its certificates, and its proxy if it names one."""

    def __init__(self, context: ssl.SSLContext | None = None) -> None:
        secure = urllib.request.HTTPSHandler(context=context or ssl.create_default_context())
        self._opener = urllib.request.build_opener(secure, _NotSentOn())
        self._opener.addheaders = [("User-Agent", "pscript-fetch"), ("Accept", "*/*")]

    def ask(self, url: str) -> Answer:
        if not url.startswith("https://"):
            raise FetchRefused("only https is spoken")
        try:
            # Only https comes this far: checked above, and by the caller at every step.
            came = self._opener.open(url, timeout=WAITS_S)  # nosec B310
        except urllib.error.HTTPError as error:
            headers = {name.lower(): value for name, value in error.headers.items()}
            error.close()
            return Answer(error.code, headers, iter(()))
        except (urllib.error.URLError, OSError, http.client.HTTPException, ValueError) as error:
            raise FetchRefused(f"the host could not be reached: {getattr(error, 'reason', error)}") from error

        def body() -> Iterator[bytes]:
            try:
                # As it comes, and not when a full piece has: what comes slowly is seen to.
                while chunk := came.read1(AT_ONCE):
                    yield chunk
            except (OSError, http.client.HTTPException) as error:
                raise FetchRefused(f"what was coming stopped: {error}") from error

        headers = {name.lower(): value for name, value in came.headers.items()}
        return Answer(came.status, headers, body(), came.close)


def _address(url: str, allowed: tuple[str, ...], what: str) -> str:
    """The host of an address, if the address is one a fetch may go to."""
    if not _WRITTEN.fullmatch(url):
        raise FetchRefused(f"{what} is not an https address in plain letters")
    try:
        parts = urllib.parse.urlsplit(url)
        port = parts.port
    except ValueError as error:
        raise FetchRefused(f"{what} is not an address") from error
    if parts.username is not None or parts.password is not None:
        raise FetchRefused(f"{what} holds a name or a password, and none is sent")
    if port not in (None, 443):
        raise FetchRefused(f"{what} names a port of its own")
    host = (parts.hostname or "").removesuffix(".")
    if not _is_host(host):
        raise FetchRefused(f"{what} names no host by a plain name")
    if host not in allowed:
        raise FetchRefused(f"{what} is at {host}, which the fetch policy does not name")
    return host


def name_of(url: str, name: str | None) -> str:
    """What the file is to be called: as it is named, or as the address ends."""
    if name is None:
        name = urllib.parse.unquote(urllib.parse.urlsplit(url).path.rsplit("/", 1)[-1])
    stem = name.split(".", 1)[0].lower()
    if not _NAME.fullmatch(name) or name.endswith(".") or stem in _DEVICES:
        raise FetchRefused(
            f"{name!r} is not a name a model's file is kept under here "
            "(letters, digits and . _ -, at most 120): give one with --name"
        )
    if not name.lower().endswith(ENDINGS):
        raise FetchRefused(
            f"{name!r} does not end as a model's file does ({', '.join(ENDINGS)}): give one with --name if it is one"
        )
    return name


@dataclass(frozen=True)
class Fetched:
    """A file that was fetched, as its origin file says it."""

    file: Path
    url: str
    hosts: tuple[str, ...]
    size: int
    sha256: str
    pinned: bool
    when: str

    def origin(self) -> dict[str, object]:
        return {
            "bytes": self.size,
            "hosts": list(self.hosts),
            "name": self.file.name,
            "pinned": self.pinned,
            "sha256": self.sha256,
            "url": self.url,
            "when": self.when,
        }


def origin_file(file: Path) -> Path:
    return file.with_name(file.name + ".origin.json")


def _plainly(url: str) -> str:
    """An address as it is written down: without what follows a `?` or `#`, and in plain letters."""
    return re.split(r"[?#]", url, maxsplit=1)[0].encode("ascii", "backslashreplace").decode("ascii")[:1000]


def _log(log: Path, kind: str, fields: Mapping[str, object]) -> None:
    journal = FileJournal(log)
    try:
        journal.append(time.time_ns(), kind, fields)
    finally:
        journal.close()


def fetch(
    url: str,
    to: Path,
    policy: FetchPolicy,
    *,
    sha256: str | None = None,
    name: str | None = None,
    log: Path | None = None,
    web: Web | None = None,
    told: Callable[[int, int | None], None] | None = None,
    clock: Callable[[], float] = time.monotonic,
) -> Fetched:
    """Fetch what is at `url` into the directory `to`, if the policy lets it be.

    What the policy, or what came, refuses is written in the log and raised.
    A log that cannot be written is found before any host is asked.
    """
    to = Path(to)
    if not to.is_dir():
        raise FetchRefused(f"{to}: no such directory: a model's file is fetched into one that is there")
    log = to / "fetched.jsonl" if log is None else Path(log)
    try:
        with open(log, "ab"):
            pass
    except OSError as error:
        raise FetchRefused(f"{log}: the log cannot be written, and nothing is fetched unwritten: {error}") from error
    try:
        fetched = _fetch(url, to, policy, sha256, name, web, told, clock)
    except FetchRefused as refused:
        # The refusal is what is said, whether or not it could be written down.
        with contextlib.suppress(OSError):
            _log(log, "fetch_refused", {"url": _plainly(url), "why": str(refused)})
        raise
    try:
        _log(log, "model_fetched", fetched.origin())
    except OSError as error:
        raise ScriptError(f"{fetched.file} was fetched, and could not be written in the log {log}: {error}") from error
    return fetched


def _fetch(
    url: str,
    to: Path,
    policy: FetchPolicy,
    sha256: str | None,
    name: str | None,
    web: Web | None,
    told: Callable[[int, int | None], None] | None,
    clock: Callable[[], float],
) -> Fetched:
    if not policy.allow:
        raise FetchRefused("the fetch policy does not allow fetching from the network")
    if sha256 is not None:
        sha256 = sha256.lower()
        if not _SHA256.fullmatch(sha256):
            raise FetchRefused("a SHA-256 is 64 of the digits 0 to 9 and a to f")
    elif policy.pinned:
        raise FetchRefused("the fetch policy takes only a file whose SHA-256 is given beforehand (--sha256)")
    if len(url) > 4096:
        raise FetchRefused("the address is longer than an address is")
    hosts = [_address(url, policy.hosts, "the address")]
    name = name_of(url, name)
    final = to / name
    if os.path.lexists(final) or os.path.lexists(origin_file(final)):
        raise FetchRefused(f"{final} is there already, and is not written over")
    # The network is reached for only now: for nothing that was refused above.
    web = web or TheWeb()

    stamp = f"{os.getpid()}.{time.time_ns()}"
    coming = to / f".{name}.{stamp}.part"
    coming_origin = to / f".{name}.origin.{stamp}.part"
    named: list[Path] = []
    at, answer = url, web.ask(url)
    try:
        while answer.status in _SENT_ON:
            answer.close()
            if len(hosts) > SENT_ON_AT_MOST:
                raise FetchRefused(f"sent on more than {SENT_ON_AT_MOST} times")
            on = answer.headers.get("location")
            if not on or len(on) > 8192:
                raise FetchRefused("sent on, to nowhere that is said")
            at = urllib.parse.urljoin(at, on)
            hosts.append(_address(at, policy.hosts + policy.through, "where it was sent on to"))
            answer = web.ask(at)
        if answer.status != 200:
            raise FetchRefused(f"the host answered {answer.status}, not with the file")
        digest, count = _fetch_body(answer, to, coming, policy, sha256, told, clock)
        fetched = Fetched(
            final,
            _plainly(url),
            tuple(dict.fromkeys(hosts)),
            count,
            digest,
            sha256 is not None,
            time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        )
        # Both are whole before either has its name, and neither is left without the other.
        try:
            with open(coming_origin, "x", encoding="utf-8") as held:
                held.write(json.dumps(fetched.origin(), sort_keys=True, ensure_ascii=True, indent=2) + "\n")
                held.flush()
                os.fsync(held.fileno())
            _given_its_name(coming, final)
            named.append(final)
            _given_its_name(coming_origin, origin_file(final))
            named.append(origin_file(final))
        except OSError as error:
            raise FetchRefused(f"the file could not be written: {error}") from error
    finally:
        answer.close()
        for left in (coming, coming_origin, *(named if len(named) == 1 else ())):
            with contextlib.suppress(OSError):
                os.unlink(left)
    return fetched


def _length(answer: Answer) -> int | None:
    said = answer.headers.get("content-length")
    if said is None:
        return None
    if not re.fullmatch(r"[0-9]{1,18}", said.strip()):
        raise FetchRefused("the host says a length that is not a number")
    return int(said)


def _fetch_body(
    answer: Answer,
    to: Path,
    coming: Path,
    policy: FetchPolicy,
    sha256: str | None,
    told: Callable[[int, int | None], None] | None,
    clock: Callable[[], float],
) -> tuple[str, int]:
    """Write what comes under the name it has while it comes; its SHA-256 and its length."""
    length = _length(answer)
    if length is not None and length > policy.at_most_bytes:
        raise FetchRefused(f"the file is {length} bytes, more than the fetch policy takes ({policy.at_most_bytes})")
    if length is not None and shutil.disk_usage(to).free < length:
        raise FetchRefused(f"the file is {length} bytes, more than there is room for in {to}")

    def written(error: OSError) -> FetchRefused:
        return FetchRefused(f"the file could not be written: {error}")

    digest, count, begun = hashlib.sha256(), 0, b""
    since, then = clock(), 0
    try:
        part = open(coming, "xb")  # noqa: SIM115 - closed below, with what is written to it
    except OSError as error:
        raise written(error) from error
    with part:
        for chunk in answer.body:
            count += len(chunk)
            if count > policy.at_most_bytes:
                raise FetchRefused(f"more came than the fetch policy takes ({policy.at_most_bytes} bytes)")
            if length is not None and count > length:
                raise FetchRefused("more came than the host said would")
            if len(begun) < 4:
                begun = (begun + chunk)[:4]
                if len(begun) == 4 and begun not in BEGINNINGS:
                    raise FetchRefused("what came does not begin as a model's file does")
            digest.update(chunk)
            try:
                part.write(chunk)
            except OSError as error:
                raise written(error) from error
            now = clock()
            if now - since >= SLOW_S:
                if count - then < SLOWEST * (now - since):
                    raise FetchRefused(f"what came was slower than {SLOWEST} bytes a second for {SLOW_S} seconds")
                since, then = now, count
            if told is not None:
                told(count, length)
        if length is not None and count != length:
            raise FetchRefused(f"what came was cut short: {count} of {length} bytes")
        if count == 0:
            raise FetchRefused("nothing came")
        if begun not in BEGINNINGS:
            raise FetchRefused("what came does not begin as a model's file does")
        if sha256 is not None and digest.hexdigest() != sha256:
            raise FetchRefused(
                f"what came is not the file that was asked for: its SHA-256 is {digest.hexdigest()}. "
                "Which of the two is right is for whoever names the file to find out"
            )
        try:
            part.flush()
            os.fsync(part.fileno())
        except OSError as error:
            raise written(error) from error
    return digest.hexdigest(), count


def _given_its_name(coming: Path, final: Path) -> None:
    """Give a whole file its name, and never in the place of another."""
    try:
        os.link(coming, final)
    except FileExistsError as error:
        raise FetchRefused(f"{final} is there already, and is not written over") from error
    except OSError:
        # Where a file cannot have a second name: looked at, then moved. Another that
        # is put there between the two is written over; nowhere else is one.
        if os.path.lexists(final):
            raise FetchRefused(f"{final} is there already, and is not written over") from None
        os.rename(coming, final)
        return
    with contextlib.suppress(OSError):
        os.unlink(coming)
