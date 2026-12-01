"""Resets the board and prints its serial log for a while.

Usage: python3 scripts/serial-log.py [PORT] [SECONDS] [STOP_REGEX]

Stops early when a line matches STOP_REGEX. Needs pyserial (PlatformIO's
Python has it: ~/.platformio/penv/bin/python).
"""

import re
import sys
import time

import serial

port = sys.argv[1] if len(sys.argv) > 1 else "/dev/cu.usbserial-210"
seconds = float(sys.argv[2]) if len(sys.argv) > 2 else 20
stop = re.compile(sys.argv[3]) if len(sys.argv) > 3 else None

with serial.Serial(port, 115200, timeout=0.5) as s:
    # EN low with IO0 high: a normal reset into the app.
    s.dtr = False
    s.rts = True
    time.sleep(0.1)
    s.rts = False
    deadline = time.time() + seconds
    buf = b""
    while time.time() < deadline:
        buf += s.read(4096)
        *lines, buf = buf.split(b"\n")
        for raw in lines:
            line = raw.decode("utf-8", "replace").rstrip()
            print(line, flush=True)
            if stop and stop.search(line):
                sys.exit(0)
    if buf:
        print(buf.decode("utf-8", "replace"))
