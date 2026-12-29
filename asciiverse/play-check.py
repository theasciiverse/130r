"""Plays 130R on any system, for the smoke workflow: the menus, the display
setting, a time trial driven with keys, pause and leaving; then the game's own
test driver in Monaco in block characters (where there is a graphics card or a
software renderer) and on the map; then two games racing each other directly.
Fails when something is not what it should be.

    python play-check.py PATH/TO/130r [--need-3d]
    (pip install pyte ptyprocess; on Windows pyte pywinpty)
"""
import os
import re
import subprocess
import sys
import tempfile
import threading
import time

import pyte

WINDOWS = sys.platform == "win32"
sys.stdout.reconfigure(line_buffering=True)
program = os.path.abspath(sys.argv[1])
need_3d = "--need-3d" in sys.argv
home = tempfile.mkdtemp()
base = {k: v for k, v in os.environ.items()
        if not k.startswith(("VTE_", "TERM_PROGRAM", "KITTY_", "GHOSTTY_", "WT_", "TMUX",
                             "NO_COLOR", "SSH_", "130R_", "R130_"))}
base.update(HOME=home, USERPROFILE=home, TERM="xterm-256color", COLORTERM="truecolor",
            LANG="C.UTF-8", R130_SKIP_SPLASH="1", R130_RACE_SEED="130")
base["R130_NO_GAMEPAD"] = "1"
if "CHECK_SOUND" not in os.environ:
    base["R130_NO_AUDIO"] = "1"
BLOCKS = set("▘▝▀▖▌▞▛▗▚▐▜▄▙▟")
DOWN, RIGHT, ESC = "\x1b[B", "\x1b[C", "\x1b"


class Game:
    count = 0

    def __init__(self, player, cols=80, rows=24, **settings):
        Game.count += 1
        self.state = os.path.join(home, player)
        self.log = os.path.join(home, f"130r-{Game.count}.log")
        self.screen = pyte.Screen(cols, rows)
        self.stream = pyte.Stream(self.screen)
        self.rest = ""
        self.lock = threading.Lock()
        run = dict(base, XDG_STATE_HOME=self.state, LOCALAPPDATA=self.state,
                   LOG_LEVEL="debug", **settings)
        if WINDOWS:
            from winpty import PtyProcess
            script = os.path.join(home, f"play-{Game.count}.cmd")
            with open(script, "w") as file:
                file.write(f"@{subprocess.list2cmdline([program])} 2>\"{self.log}\"\n@exit %errorlevel%\n")
            self.pty = PtyProcess.spawn(["cmd.exe", "/c", script], dimensions=(rows, cols), env=run)
        else:
            from ptyprocess import PtyProcessUnicode
            self.pty = PtyProcessUnicode.spawn(
                ["/bin/sh", "-c", 'exec "$1" 2>"$2"', "sh", program, self.log],
                dimensions=(rows, cols), env=run)
        threading.Thread(target=self.read, daemon=True).start()

    def read(self):
        while True:
            try:
                text = self.pty.read(65536)
            except Exception:
                return
            for query, answer in (("\x1b[6n", "\x1b[1;1R"), ("\x1b[c", "\x1b[?62;22c")):
                if query in text:
                    self.pty.write(answer)
            text = self.rest + text
            cut = text.rfind("\x1b")
            self.rest = ""
            if cut >= 0 and not re.match(r"\x1b(\[[0-9;:<>?=$ ]*[a-zA-Z~]|[^\[_\]P])", text[cut:]):
                text, self.rest = text[:cut], text[cut:]
            # pyte prints graphics queries, and does not know some modes
            text = re.sub(r"\x1b_.*?\x1b\\", "", text, flags=re.S)
            with self.lock:
                self.stream.feed(re.sub(r"\x1b\[([<>?=][0-9;]*u|\?[0-9;]*\$p|>[0-9;]*q)", "", text))

    def text(self):
        with self.lock:
            return "\n".join(self.screen.display)

    def fail(self, what):
        print(self.text())
        print("".join(open(self.log, encoding="utf-8", errors="replace").readlines()[-30:]))
        sys.exit(f"FAILED   {what}")

    def wait(self, what, seen, seconds=40, hold=None):
        if isinstance(seen, str):
            words = seen.split("|")
            seen = lambda t: all(word in t for word in words)
        end = time.time() + seconds
        while time.time() < end:
            if seen(self.text()):
                print(f"ok       {what}")
                return
            if hold:
                self.key(hold)
            time.sleep(0.1)
        self.fail(what)

    def key(self, text):
        self.pty.write(text)

    def down_to(self, entry):
        """Moves the menu cursor to an entry."""
        for _ in range(14):
            if re.search(r"> " + entry, self.text()):
                return
            self.key(DOWN)
            time.sleep(0.4)
        self.fail(f"no way to {entry}")

    def speed(self):
        found = re.search(r"SPEED\s+(\d+) km/h", self.text())
        return int(found[1]) if found else 0

    def in_blocks(self):
        return sum(c in BLOCKS for c in self.text()) > 500

    def leaves(self):
        end = time.time() + 30
        while self.pty.isalive():
            if time.time() > end:
                self.fail("it does not leave")
            time.sleep(0.1)
        assert not self.pty.exitstatus, self.pty.exitstatus
        print("ok       it leaves")


print("--- menus and a time trial with keys, 80x24")
game = Game("menus")
game.wait("a new driver", "Enter your name")
game.key("Pat")
time.sleep(0.5)
game.key("\r")
game.wait("the menu", "Time Trial|Settings")
game.down_to("Settings")
game.key("\r")
game.wait("the settings", "Display: Auto")
game.down_to("Display")
game.key(RIGHT)
game.wait("the display setting", "Display: 3D view")
for name in ("3D blocks", "Textmode", "Auto"):
    game.key(RIGHT)
    game.wait(f"display {name}", f"Display: {name}")
game.key(ESC)
game.wait("the menu again", "Time Trial|Settings")
for _ in range(10):
    if "> Time Trial" in game.text():
        break
    game.key("\x1b[A")
    time.sleep(0.4)
game.key("\r")
game.wait("the circuits, with their source", "Select circuit|OpenStreetMap")
game.key("\r")
game.wait("the schemes", "Select scheme")
game.key("\r")
game.wait("the weather", "Select weather")
game.key("\r")
game.wait("the tires", "Select starting Compound")
game.key("\r")
game.wait("the track", "SPEED|LAP 1|Monza")
game.wait("full speed ahead", lambda t: game.speed() > 60, hold="w")
print("         drawn", "in blocks" if game.in_blocks() else "as a map from above")
game.key("a")
time.sleep(0.6)
game.wait("the brakes", lambda t: game.speed() < 30, hold="s")
time.sleep(0.5)
game.key(ESC)
game.wait("pause", "PAUSED")
game.key("q")
game.wait("the question", "Quit session?")
game.key("y")
game.wait("back in the menu", "Time Trial|Settings")
game.key("\x03")
game.leaves()
assert os.path.isfile(os.path.join(game.state, "130r", "profile.json"))
print("ok       the driver is saved")

for display in ("blocks", "map"):
    print(f"--- the test driver in Monaco, {display}, 100x30")
    game = Game(display, 100, 30, R130_AUTOSTART="1", R130_CIRCUIT="monaco", R130_BOT="1",
                R130_CELLS="1" if display == "blocks" else "0")
    game.wait("Monaco", "Monaco|SPEED")
    if display == "blocks":
        end = time.time() + 20
        while not game.in_blocks() and "No 3D view" not in game.text() and time.time() < end:
            time.sleep(0.1)
        if game.in_blocks():
            print("ok       the 3D view in blocks")
        elif "No 3D view" in game.text() and not need_3d:
            print("ok       no graphics card here: the map, and a line that says why")
            print("        ", re.search(r"No 3D view.*", game.text())[0].strip())
        else:
            game.fail("no 3D view")
    game.wait("fast", lambda t: game.speed() > 150)
    end, slow = time.time() + 15, 0
    while time.time() < end:
        slow += game.speed() < 20
        time.sleep(0.5)
    if slow > 5:
        game.fail("the driver got stuck")
    print("ok       fifteen seconds through the streets")
    game.key("\x03")
    game.leaves()

print("--- two games, one race, directly between them")
host = Game("host", 80, 24, R130_CELLS="0", R130_BOT="1")
guest = Game("guest", 80, 24, R130_CELLS="0", R130_BOT="1")
for player, name in ((host, "Pat"), (guest, "Sam")):
    player.wait("a new driver", "Enter your name")
    player.key(name)
    time.sleep(0.5)
    player.key("\r")
    player.wait("the menu", "Time Trial|Settings")
    player.down_to("Multiplayer")
    player.key("\r")
    player.wait("multiplayer", "Host race|Join race")
host.key("\r")
host.wait("the host's choices", "Host setup")
host.down_to("Connection")
host.key(RIGHT)
host.wait("a direct race", "Direct (LAN or VPN)")
host.key("\r")
host.wait("the lobby", "Host lobby|TICKET endpoint")
time.sleep(1)
lines = [re.sub(r"[│║|]", " ", line).strip() for line in host.text().splitlines()]
start = next(i for i, line in enumerate(lines) if "TICKET endpoint" in line)
ticket = lines[start].split("TICKET ", 1)[1].strip()
for line in lines[start + 1:]:
    if not re.fullmatch(r"[a-z0-9]+", line):
        break
    ticket += line
guest.down_to("Join race")
guest.key("\r")
guest.wait("the place for the ticket", "Join race")
guest.key(ticket)
time.sleep(0.5)
guest.key("\r")
guest.wait("the host's lobby", "Join lobby|PLAYERS 2/8")
guest.key("r")
host.wait("both ready", "All ready")
host.key("\r")
for player in (host, guest):
    player.wait("the race", "Multiplayer|SPEED|POS")
for player in (host, guest):
    player.wait("moving", lambda t: player.speed() > 60, 60, hold="w")
if "DIRECT" not in host.text() + guest.text():
    guest.fail("no direct link")
print("ok       a direct link")
for player in (guest, host):
    player.key("\x03")
    player.leaves()
print("all right")
