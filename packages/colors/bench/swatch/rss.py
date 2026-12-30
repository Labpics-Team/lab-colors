"""Sample the whole launched browser's summed working set, including shared pages in each process."""
import json
import sys
import threading
import time
import psutil

root = psutil.Process(int(sys.argv[1]))
start = time.monotonic()
samples = []
finished = threading.Event()

def sample():
    total, count = 0, 0
    for process in [root, *root.children(recursive=True)]:
        try:
            total += process.memory_info().rss
            count += 1
        except (psutil.AccessDenied, psutil.NoSuchProcess):
            pass
    samples.append([round((time.monotonic() - start) * 1000, 2), total, count])

def watch():
    while not finished.wait(0.01):
        sample()

sample()
print(json.dumps({"initial": samples[0], "psutil": psutil.__version__}), flush=True)
thread = threading.Thread(target=watch)
thread.start()
sys.stdin.readline()
finished.set()
thread.join()
sample()
print(json.dumps(samples), flush=True)
