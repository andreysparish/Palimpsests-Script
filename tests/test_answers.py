"""Which messages an actor answers: so that one who is answered back does not answer that in its turn,
and a run can take many files where it took one."""

from __future__ import annotations

from pathlib import Path

import pytest

from palimpsests_script.adapter import ConfigError, GaveUp
from palimpsests_script.language.actor import ConfigError as LanguageConfigError
from test_eye import RED, Says, box, eye, handed
from test_eye import described as eye_described
from test_language_files import Kernel, actor_of, journal
from test_language_files import described as language_described


def test_a_language_actor_answers_only_what_is_its_to_answer(tmp_path: Path) -> None:
    for part in ("in", "out"):
        (tmp_path / part).mkdir()
    check = {"from": "reviewer", "schema": "check/1", "body": {"text": "not clear", "ok": False}}
    first, second = journal(tmp_path, "one"), journal(tmp_path, "two")
    # Two documents, and what was said back of each: only the documents are turns.
    kernel = Kernel(tmp_path, [first, check, second, check])
    actor = actor_of(kernel, language_described(turns=2, then_hears=2, answers=["journal/1"]))
    actor.run()
    assert kernel.ops("recv", "send") == ["recv", "send", "recv", "recv", "send", "recv"]
    assert not actor.unanswered and not actor.refused
    # Both documents come before anything is said back: it stays for a word of each, and no more.
    kernel = Kernel(tmp_path, [first, second, check, check, check])
    actor_of(kernel, language_described(turns=2, then_hears=2, answers=["journal/1"])).run()
    assert kernel.ops("recv", "send") == ["recv", "send", "recv", "send", "recv", "recv"]
    assert len(kernel.messages) == 1
    # What comes from outside when its turns are done is taken, is nobody's word, and is not answered.
    late = journal(tmp_path, "three")
    kernel = Kernel(tmp_path, [first, second, late, check, check])
    actor_of(kernel, language_described(turns=2, then_hears=2, answers=["journal/1"])).run()
    assert kernel.ops("send") == ["send", "send"] and kernel.messages == []
    # One it could not answer is not its last, and no word is waited for in answer to it.
    kernel = Kernel(tmp_path, [first, second, check], refuse={"send"})
    refused = actor_of(kernel, language_described(turns=2, then_hears=2, answers=["journal/1"]))
    refused.run()
    assert refused.refused == 2 and kernel.messages == [check]
    # Without the key every message is a turn, as before: the second turn answers the check.
    kernel = Kernel(tmp_path, [first, check, second, check])
    actor_of(kernel, language_described(turns=2)).run()
    assert kernel.ops("recv", "send") == ["recv", "send", "recv", "send"]
    assert len(kernel.messages) == 2
    # What is heard is waited for as any message is: when none of its own comes, it gives up.
    kernel = Kernel(tmp_path, [check, check])
    with pytest.raises(Exception, match="no message came"):
        actor_of(kernel, language_described(turns=1, answers=["journal/1"])).run()
    assert kernel.ops("recv", "send") == ["recv", "recv", "recv"]
    # Any of several schemas is answered.
    kernel = Kernel(tmp_path, [check, first])
    actor_of(kernel, language_described(turns=2, answers=["journal/1", "check/1"])).run()
    assert kernel.ops("recv", "send") == ["recv", "send", "recv", "send"]


def test_an_actor_that_looks_answers_only_what_is_its_to_answer(tmp_path: Path) -> None:
    (digest,) = box(tmp_path, RED)
    caption = {"from": "writer", "schema": "caption/1", "body": {"text": "x"}}
    kernel = Kernel(tmp_path, [handed(digest), caption, handed(digest), caption])
    sight = Says("Red.")
    out = {"name": "seen-{n}.md", "type": "text/markdown"}
    actor = eye(tmp_path, kernel, eye_described(turns=2, then_hears=2, answers=["picture/1"], writes_out=out), sight)
    actor.run()
    assert kernel.ops("recv", "send") == ["recv", "send", "recv", "recv", "send", "recv"]
    # Each picture was looked at once, and what was said of each left under its own name.
    assert len(sight.shown) == 2
    assert [fields["name"] for op, fields in kernel.asked if op == "file_out"] == ["seen-1.md", "seen-2.md"]
    # Both pictures come before anything is said back: it stays for a word of each.
    kernel = Kernel(tmp_path, [handed(digest), handed(digest), caption, caption, caption])
    eye(tmp_path, kernel, eye_described(turns=2, then_hears=2, answers=["picture/1"]), Says("Red.")).run()
    assert kernel.ops("recv", "send") == ["recv", "send", "recv", "send", "recv", "recv"] and len(kernel.messages) == 1
    # One it could say nothing of is not its last: the next is looked at, and one word is stayed for.
    kernel = Kernel(tmp_path, [handed("0" * 64), handed(digest), caption, caption])
    patient = eye(tmp_path, kernel, eye_described(turns=2, then_hears=2, answers=["picture/1"]), Says("Red."))
    patient.run()
    assert patient.unanswered == 1 and kernel.ops("send") == ["send"] and kernel.messages == [caption]
    # Without the key the caption is taken for a picture, which it is not, and is its last.
    kernel = Kernel(tmp_path, [handed(digest), caption, handed(digest)])
    plain = eye(tmp_path, kernel, eye_described(turns=3), Says("Red."))
    plain.run()
    assert plain.unanswered == 1 and len(kernel.messages) == 1
    # A turn is counted when what is its to answer comes, however the answering goes.
    kernel = Kernel(tmp_path, [caption, handed("0" * 64), handed(digest), handed(digest)])
    failing = eye(tmp_path, kernel, eye_described(turns=2, answers=["picture/1"]), Says("Red."))
    failing.run()
    assert failing.unanswered == 1 and kernel.ops("send") == ["send"] and len(kernel.messages) == 1
    with pytest.raises(GaveUp):
        eye(tmp_path, Kernel(tmp_path, [caption]), eye_described(answers=["picture/1"]), Says("Red.")).run()


@pytest.mark.parametrize("answers", ["journal/1", [""], [1], ["a"] * 65, {"a": 1}])
def test_what_is_answered_is_a_short_list_of_schemas(answers: object) -> None:
    with pytest.raises((ConfigError, LanguageConfigError), match="answers"):
        language_described(answers=answers)
    with pytest.raises(ConfigError, match="answers"):
        eye_described(answers=answers)
    assert language_described()["answers"] == [] and eye_described()["answers"] == []
    assert language_described(answers=["a/1"] * 64)["answers"] == ["a/1"] * 64
