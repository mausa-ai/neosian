"""What is stored may hold sequences that steer a terminal. A person sees the text
without them; a pipe gets every byte."""

from __future__ import annotations

from tests.contract.support import Binary
from tests.contract.test_login_output import terminal, unix

STORED = "one \x1b[31mred\x1b[0m word \x1b]0;another title\x07here\n| a\t| b\x08\n"


@unix
def test_a_document_cannot_steer_the_terminal_that_shows_it(binary: Binary) -> None:
    path = "/user/notes/one"
    made = binary.run("memory", "create", path, "--content", STORED)
    assert made.returncode == 0, made.stderr
    piped = binary.run("memory", "view", path)
    assert "\x1b[31mred" in piped.stdout and "\x07here" in piped.stdout
    env = {**binary.environment(), "TERM": "xterm-256color"}
    code, shown = terminal(binary, ["memory", "view", path], env, [])
    assert code == 0, shown
    assert "one red word here" in shown and " b" in shown
    assert not {"\x1b", "\x07", "\x08"} & set(shown), shown
