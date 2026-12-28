"""Finds the first knockout in a match between bots, and takes a picture of it.

    python3 harness/examples/knockout.py
    python3 harness/examples/knockout.py target/release/spiders --control

The first one asks the harness, which needs no screen. The second one asks the
real game, after `cargo build -p client --release`. The commands are the same,
and so are the hashes that come out. The files go into the folder `knockout`.
"""

import json
import subprocess
import sys
from pathlib import Path

HARNESS = "cargo run --quiet --package harness --release -- control".split()

program = subprocess.Popen(
    sys.argv[1:] or HARNESS, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
)


def do(command, **details):
    """Sends one command, waits for its answer and returns it."""
    program.stdin.write(json.dumps({"do": command, **details}) + "\n")
    program.stdin.flush()
    line = program.stdout.readline()
    if not line:
        sys.exit("The program has ended.")
    answer = json.loads(line)
    if not answer["ok"]:
        sys.exit(f"{command}: {answer['error']}")
    return answer


folder = Path("knockout")
folder.mkdir(exist_ok=True)

# Time stands still until a command lets it pass.
do("start", players=4, seed=7, bots=[0, 1, 2, 3])
do("save", slot="beginning")

# Up to a minute, but it stops in the frame where somebody goes down.
found = do("step", until="knocked_out", frames=3600)
event = found["event"] or sys.exit("Nobody went down.")
print(f"Player {event['by']} knocks out player {event['player']} in frame {found['frame']}.")

# Back to the beginning, and up to a moment before it.
do("load", slot="beginning")
do("step", frames=found["frame"] - 6)
do("screenshot", path=str(folder / "before.png"))

# The same match again, down to the last bit.
again = do("step", frames=6)
assert again["hash"] == found["hash"], "The match went differently this time."

do("step", frames=8)
do("screenshot", path=str(folder / "after.png"))
for player in do("state")["players"]:
    print(f"  {player['color']}: {'down' if player['spider']['down'] else 'standing'}")

do("save_replay", path=str(folder / "knockout.replay"))
print(f"The hash in frame {again['frame']} is {again['hash']}.")
print(f"Two pictures and the replay are in {folder.resolve()}.")

do("quit")
program.wait()
