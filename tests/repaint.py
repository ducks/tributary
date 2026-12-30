import os

from terminal import Session


def disrupt(t):
    # Reproduce SSH and the supervisor writing to the shared alternate screen.
    os.write(
        t.tty,
        b"\x1b[28;1Hclient_loop: send disconnect\r\n"
        b"SSH disconnected\r\nReconnected to Everyware\r\n",
    )
    t.pump(0.12)
    assert "Reconnected to Everyware" in t.text()


def recover(disrupted):
    with Session("--demo") as t:
        t.wait("DEMO", 3)
        t.send("ikeep this draft")
        t.esc()
        t.send("D")
        t.wait("reconnecting", 3)
        if disrupted:
            disrupt(t)
        t.wait("Recovered", 4)
        t.pump(0.2)
        return t.text()


assert recover(False) == recover(True), "External terminal output survived reconnect"
with Session("--demo") as t:
    t.wait("DEMO", 3)
    t.send("iunsent draft")
    before = t.text()
    disrupt(t)
    t.send(b"\x0c")
    assert t.text() == before
    t.send(" preserved")
    assert "unsent draft preserved" in t.text()
print("Reconnect and manual full repaint passed")
